use crate::{Error, Result, disk};
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

pub(crate) struct Roots {
    pub home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub policy: PathBuf,
}

impl Roots {
    pub fn system() -> Result<Self> {
        let home = env::home_dir()
            .ok_or_else(|| Error::new("unreadable", "Home directory is unavailable."))?;
        let home = canonical_dir(&home)?;
        let alternate = env::var_os("CLAUDE_CONFIG_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        if alternate.as_ref().is_some_and(|p| !p.is_absolute()) {
            return Err(Error::new(
                "invalidValue",
                "Set CLAUDE_CONFIG_DIR to an absolute directory path.",
            ));
        }
        #[cfg(target_os = "macos")]
        let policy = PathBuf::from("/Library/Application Support/ClaudeCode");
        #[cfg(windows)]
        let policy = env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
            .join("ClaudeCode");
        #[cfg(not(any(windows, target_os = "macos")))]
        let policy = PathBuf::from("/etc/claude-code");
        Ok(Self::new(home, alternate, policy))
    }

    pub fn new(home: PathBuf, alternate: Option<PathBuf>, policy: PathBuf) -> Self {
        let (config, state) = match alternate {
            Some(config) => {
                let config = normalize(config);
                let state = config.join(".claude.json");
                (config, state)
            }
            None => (home.join(".claude"), home.join(".claude.json")),
        };
        Self {
            home,
            config,
            state,
            policy,
        }
    }

    pub fn managed_settings(&self) -> (Vec<PathBuf>, bool) {
        let mut files = vec![self.policy.join("managed-settings.json")];
        let dir = self.policy.join("managed-settings.d");
        match disk::checked_path(&dir) {
            Ok(None) => return (files, true),
            Ok(Some(m)) if m.is_dir() => (),
            _ => return (files, false),
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return (files, false);
        };
        let mut complete = true;
        let mut dropins = Vec::new();
        for item in entries {
            let Ok(item) = item else {
                complete = false;
                continue;
            };
            let path = item.path();
            let name = item.file_name();
            if !name.to_string_lossy().starts_with('.')
                && path.extension().is_some_and(|ext| ext == "json")
            {
                dropins.push(path);
            }
        }
        dropins.sort();
        files.extend(dropins);
        (files, complete)
    }
}

pub(crate) struct Project {
    pub launch: PathBuf,
    pub git_root: Option<PathBuf>,
    pub main_checkout: Option<PathBuf>,
    pub local_base: PathBuf,
    pub state_key: Option<String>,
    pub git_unknown: bool,
}

impl Project {
    pub fn resolve(launch: &Path, roots: &Roots) -> Result<Self> {
        let launch = canonical_dir(launch)?;
        let mut git_root = None;
        let mut main_checkout = None;
        let mut git_unknown = false;
        for base in launch.ancestors() {
            let marker = base.join(".git");
            match fs::symlink_metadata(&marker) {
                Ok(meta) => {
                    git_root = Some(base.to_path_buf());
                    if meta.is_dir() && !disk::is_link(&meta) {
                        main_checkout = Some(base.to_path_buf());
                    } else if meta.is_file() && !disk::is_link(&meta) {
                        match root_for_gitfile(base, &marker) {
                            Some(root) => main_checkout = Some(root),
                            None => git_unknown = true,
                        }
                    } else {
                        git_unknown = true;
                    }
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    git_unknown = true;
                    break;
                }
            }
        }
        let local_base = main_checkout
            .as_ref()
            .filter(|p| !cfg!(windows) && **p != roots.home && owned_by_caller(p))
            .cloned()
            .unwrap_or_else(|| launch.clone());
        // Unlike shared settings or a project MCP write, the CLI's local MCP state
        // and trust are keyed by the canonical main checkout for Git worktrees.
        let state_key = if git_unknown {
            None
        } else {
            Some(path_string(
                main_checkout
                    .as_deref()
                    .or(git_root.as_deref())
                    .unwrap_or(&launch),
            )?)
        };
        Ok(Self {
            state_key,
            local_base,
            launch,
            git_root,
            main_checkout,
            git_unknown,
        })
    }

    pub fn shared_settings(&self) -> PathBuf {
        self.launch.join(".claude/settings.json")
    }
    pub fn local_settings(&self) -> PathBuf {
        self.local_base.join(".claude/settings.local.json")
    }
    pub fn legacy_local(&self) -> Option<PathBuf> {
        (self.local_base != self.launch).then(|| self.launch.join(".claude/settings.local.json"))
    }
    pub fn config_home(&self, roots: &Roots) -> bool {
        self.local_base == self.launch
            && (self.launch == roots.home || self.launch.join(".claude") == roots.config)
    }
}

fn root_for_gitfile(base: &Path, marker: &Path) -> Option<PathBuf> {
    let text = disk::read(marker, 8192).ok()??.text;
    let gitdir = text.trim_end().strip_prefix("gitdir: ")?;
    let gitdir = normalize(base.join(gitdir));
    if gitdir.parent()?.file_name()? != "worktrees" {
        return Some(base.to_path_buf());
    }
    let common = gitdir.parent()?.parent()?;
    if common.file_name()? != ".git" {
        return None;
    }
    let relative = disk::read(&gitdir.join("commondir"), 8192).ok()??.text;
    if normalize(gitdir.join(relative.trim_end())) != common {
        return None;
    }
    let backlink = disk::read(&gitdir.join("gitdir"), 8192).ok()??.text;
    if normalize(gitdir.join(backlink.trim_end())) != marker {
        return None;
    }
    common.parent().map(Path::to_path_buf)
}

fn owned_by_caller(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions or parameters.
        let user = unsafe { libc::getuid() };
        [path.to_path_buf(), path.join(".git"), path.join(".claude")]
            .iter()
            .enumerate()
            .all(|(i, item)| match fs::symlink_metadata(item) {
                Ok(meta) => meta.uid() == user,
                Err(e) => i == 2 && e.kind() == std::io::ErrorKind::NotFound,
            })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

pub(crate) fn canonical_dir(path: &Path) -> Result<PathBuf> {
    let mut path = path
        .canonicalize()
        .map_err(|e| Error::io("Cannot resolve directory", &e))?;
    #[cfg(windows)]
    if let Some(s) = path.to_str() {
        if let Some(drive) = s.strip_prefix(r"\\?\") {
            path = if let Some(unc) = drive.strip_prefix("UNC\\") {
                PathBuf::from(format!(r"\\{unc}"))
            } else {
                PathBuf::from(drive)
            };
        }
    }
    if !path.is_dir() {
        return Err(Error::new("blocked", "Choose a directory."));
    }
    Ok(std::mem::take(&mut path))
}

pub(crate) fn path_string(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::new("blocked", "Configuration paths must be valid Unicode."))
}

fn normalize(path: PathBuf) -> PathBuf {
    let mut normalized = PathBuf::new();
    for item in path.components() {
        match item {
            Component::CurDir => (),
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(item),
        }
    }
    normalized
}
