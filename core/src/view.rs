use crate::{
    Error, Kind, Result, SUPPORTED_CLI, Scope, disk,
    json_patch::{self, Edit},
    paths::{Project, Roots},
    preview, providers, schema,
};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    borrow::Cow,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) enum Loaded {
    Missing,
    Present(disk::FileContents, Value),
    Failed(Error),
}

impl Loaded {
    fn load(path: &Path) -> Self {
        match disk::read(path, disk::MAX_BYTES) {
            Ok(Some(raw)) => match disk::parse_object(&raw.text) {
                Ok(value) => Self::Present(raw, value),
                Err(e) => Self::Failed(e),
            },
            Ok(None) => Self::Missing,
            Err(e) => Self::Failed(e),
        }
    }
    pub(crate) fn value(&self) -> Option<&Value> {
        if let Self::Present(_, value) = self {
            Some(value)
        } else {
            None
        }
    }
}

pub(crate) struct Document {
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) scope: Scope,
    pub(crate) path: PathBuf,
    pub(crate) prefix: Vec<String>,
    pub(crate) file: Arc<Loaded>,
    write_target: bool,
}

impl Document {
    pub(crate) fn object(&self) -> Result<Option<&Map<String, Value>>> {
        let mut value = match &*self.file {
            Loaded::Missing => return Ok(None),
            Loaded::Present(_, value) => value,
            Loaded::Failed(e) => return Err(e.clone()),
        };
        for part in &self.prefix {
            let Some(next) = value.as_object().ok_or_else(mcp_shape)?.get(part) else {
                return Ok(None);
            };
            value = next;
        }
        value.as_object().map(Some).ok_or_else(mcp_shape)
    }

    pub(crate) fn writable(&self) -> bool {
        self.write_target && self.object().is_ok() && disk::writable(&self.path)
    }

    fn source(&self) -> Source {
        let object = self.object();
        let (status, issue) = match (&*self.file, &object) {
            (_, Err(e)) => (
                match e.code {
                    "invalidJson" | "invalidValue" => Status::Invalid,
                    "blocked" => Status::Blocked,
                    _ => Status::Unreadable,
                },
                Some(e.message.clone()),
            ),
            (Loaded::Missing, _) => (Status::Missing, None),
            _ => (Status::Present, None),
        };
        Source {
            id: self.id.clone(),
            kind: self.kind,
            scope: self.scope,
            path: self.path.to_string_lossy().into_owned(),
            prefix: self.prefix.clone(),
            status,
            issue,
            writable: self.writable(),
            data: object.ok().flatten().map(|v| preview::masked(self.kind, v)),
        }
    }

    pub(crate) fn reveal(&self, path: &[String]) -> Result<Option<String>> {
        self.check_path(path)?;
        self.object()?;
        let Loaded::Present(raw, value) = &*self.file else {
            return Ok(None);
        };
        disk::unchanged(&self.path, Some(raw))?;
        let path = self.full_path(path);
        if path.is_empty() {
            return Ok(Some(raw.text.clone()));
        }
        if json_patch::at(value, &path).is_none() {
            return Ok(None);
        }
        json_patch::raw_at(&raw.text, &path).map(Some)
    }

    pub(crate) fn assert_unchanged(&self) -> Result<()> {
        match &*self.file {
            Loaded::Missing => disk::unchanged(&self.path, None),
            Loaded::Present(raw, _) => disk::unchanged(&self.path, Some(raw)),
            Loaded::Failed(error) => Err(error.clone()),
        }
    }

    pub(crate) fn provider_text(&self) -> Result<Option<&str>> {
        match &*self.file {
            Loaded::Missing => Ok(None),
            Loaded::Present(raw, _) => Ok(Some(raw.text.as_str())),
            Loaded::Failed(error) => Err(error.clone()),
        }
    }

    pub(crate) fn prepare_provider(&self, edits: &[(Vec<String>, Option<String>)]) -> Result<String> {
        self.assert_unchanged()?;
        if self.kind != Kind::Settings || !matches!(self.scope, Scope::User | Scope::Local) || !self.writable() {
            return Err(Error::new("blocked", "Use a writable user or project-local settings file."));
        }
        let (before, base) = match &*self.file {
            Loaded::Present(raw, value) => (Some(value), raw.text.as_str()),
            Loaded::Missing => (None, "{}\n"),
            Loaded::Failed(error) => return Err(error.clone()),
        };
        let mut text = Cow::Borrowed(base);
        for (path, value) in edits {
            let edit = value.as_deref().map_or(Edit::Remove, Edit::Set);
            text = Cow::Owned(json_patch::patch(&text, path, edit)?);
            if text.len() > disk::MAX_BYTES {
                return Err(Error::new("invalidValue", "The updated settings exceed the size limit."));
            }
        }
        let updated = disk::parse_object(&text)?;
        schema::validate_update(before.unwrap_or(&json!({})), &updated, self.scope)?;
        Ok(text.into_owned())
    }

    pub(crate) fn save_provider(&self, text: &str) -> Result<()> {
        let loaded = match &*self.file {
            Loaded::Present(raw, _) => Some(raw),
            Loaded::Missing => None,
            Loaded::Failed(error) => return Err(error.clone()),
        };
        disk::store_private(&self.path, loaded, text)
    }

    pub(crate) fn save(&self, edits: &[(&[String], Edit<'_>)]) -> Result<()> {
        for (path, _) in edits {
            self.check_path(path)?;
        }
        if !self.write_target {
            return Err(Error::new("blocked", "This scope is read-only."));
        }
        let (loaded, before, base) = match &*self.file {
            Loaded::Missing => (None, None, "{}\n"),
            Loaded::Present(raw, value) => (Some(raw), Some(value), raw.text.as_str()),
            Loaded::Failed(e) => return Err(e.clone()),
        };
        disk::unchanged(&self.path, loaded)?;
        if !self.writable() {
            return Err(Error::new(
                "blocked",
                "This configuration path is not writable.",
            ));
        }
        let mut after = Cow::Borrowed(base);
        for &(path, edit) in edits {
            if let Edit::Set(raw) | Edit::Append(raw) = edit {
                let value = schema::parse_entry(raw)?;
                if self.kind == Kind::Mcp {
                    if !schema::mcp_name(&path[0]) {
                        return Err(Error::new(
                            "invalidValue",
                            "MCP name is reserved or invalid. Use letters, numbers, hyphens, and underscores.",
                        ));
                    }
                    schema::validate_mcp(&value)?;
                }
            }
            let full = self.full_path(path);
            after = Cow::Owned(if full.is_empty() {
                match edit {
                    Edit::Set(raw) => {
                        let mut text = raw.to_string();
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        text
                    }
                    _ => {
                        return Err(Error::new(
                            "blocked",
                            "Only a JSON object can replace settings.",
                        ));
                    }
                }
            } else {
                if self.kind == Kind::Mcp && matches!(edit, Edit::Append(_)) {
                    return Err(Error::new("blocked", "Edit a single MCP server by name."));
                }
                json_patch::patch(&after, &full, edit)?
            });
            if after.len() > disk::MAX_BYTES {
                return Err(Error::new(
                    "invalidValue",
                    "The updated file exceeds the size limit.",
                ));
            }
        }
        let updated = disk::parse_object(&after)?;
        if self.kind == Kind::Settings {
            schema::validate_update(before.unwrap_or(&json!({})), &updated, self.scope)?;
        }
        if after != base {
            disk::store(&self.path, loaded, &after)?;
        }
        Ok(())
    }

    fn check_path(&self, path: &[String]) -> Result<()> {
        if path.len() > 48
            || path
                .iter()
                .any(|segment| segment.len() > 16_384 || segment.contains('\0'))
        {
            return Err(Error::new(
                "invalidValue",
                "Configuration field path is too long or invalid.",
            ));
        }
        if self.kind == Kind::Mcp && path.len() != 1 {
            return Err(Error::new(
                "blocked",
                "Only individual MCP server entries are accessible.",
            ));
        }
        Ok(())
    }

    fn full_path(&self, path: &[String]) -> Vec<String> {
        self.prefix.iter().chain(path).cloned().collect()
    }
}

fn mcp_shape() -> Error {
    Error::new(
        "invalidValue",
        "Expected an object at the MCP scope's JSON path.",
    )
}

// Linux CLI 2.1.345 walks physical launch ancestry, excluding the filesystem root.
// Load farthest to nearest so the nearer file supplies the whole same-name entry.
fn project_mcp_dirs(launch: &Path) -> impl Iterator<Item = &Path> {
    launch
        .ancestors()
        .take_while(|directory| directory.parent().is_some())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
}

pub(crate) struct View {
    pub(crate) project: Project,
    generation: u64,
    pub(crate) docs: Vec<Document>,
    pub(crate) state: Arc<Loaded>,
    pub(crate) providers: providers::Library,
    pub(crate) managed_directory_read: bool,
}

impl View {
    pub(crate) fn load(project: Project, roots: &Roots, generation: u64) -> Self {
        let mut files: HashMap<PathBuf, Arc<Loaded>> = HashMap::new();
        let mut read = |p: &Path| {
            files
                .entry(p.to_path_buf())
                .or_insert_with(|| Arc::new(Loaded::load(p)))
                .clone()
        };
        let state = read(&roots.state);
        let mut docs = Vec::<Document>::new();
        let mut add = |id: &str, kind, scope, path: PathBuf, prefix: Vec<String>, writable| {
            let file = read(&path);
            docs.push(Document {
                id: id.to_owned(),
                kind,
                scope,
                path,
                prefix,
                file,
                write_target: writable,
            });
        };
        use {Kind::*, Scope::*};
        add(
            "user-settings",
            Settings,
            User,
            roots.config.join("settings.json"),
            vec![],
            true,
        );
        add(
            "project-settings",
            Settings,
            Project,
            project.shared_settings(),
            vec![],
            true,
        );
        if let Some(path) = project.legacy_local() {
            add(
                "legacy-local-settings",
                Settings,
                LegacyLocal,
                path,
                vec![],
                false,
            );
        }
        add(
            "local-settings",
            Settings,
            Local,
            project.local_settings(),
            vec![],
            !project.git_unknown || cfg!(windows),
        );
        let (managed, managed_directory_read) = roots.managed_settings();
        for (index, path) in managed.iter().enumerate() {
            add(
                &format!("managed-settings-{index}"),
                Settings,
                Managed,
                path.clone(),
                vec![],
                false,
            );
        }
        add(
            "user-mcp",
            Mcp,
            User,
            roots.state.clone(),
            vec!["mcpServers".into()],
            true,
        );
        for (index, directory) in project_mcp_dirs(&project.launch).enumerate() {
            let selected = directory == project.launch.as_path();
            let id = if selected {
                "project-mcp".to_owned()
            } else {
                format!("ancestor-mcp-{index}")
            };
            add(
                &id,
                Mcp,
                Project,
                directory.join(".mcp.json"),
                vec!["mcpServers".into()],
                selected,
            );
        }
        if let Some(key) = &project.state_key {
            add(
                "local-mcp",
                Mcp,
                Local,
                roots.state.clone(),
                vec!["projects".into(), key.clone(), "mcpServers".into()],
                true,
            );
        }
        for (index, path) in managed.iter().enumerate() {
            add(
                &format!("managed-settings-mcp-{index}"),
                Mcp,
                Managed,
                path.clone(),
                vec!["managedMcpServers".into()],
                false,
            );
        }
        add(
            "managed-mcp",
            Mcp,
            Managed,
            roots.policy.join("managed-mcp.json"),
            vec!["mcpServers".into()],
            false,
        );
        if project.state_key.is_none() {
            docs.push(Document {
                id: "local-mcp".into(),
                kind: Mcp,
                scope: Local,
                path: roots.state.clone(),
                prefix: vec![],
                write_target: false,
                file: Arc::new(Loaded::Failed(Error::new(
                    "blocked",
                    "Cannot confirm the local MCP project key.",
                ))),
            });
        }
        docs.retain(|doc| {
            if doc.id.starts_with("ancestor-mcp-") {
                return !matches!(&*doc.file, Loaded::Missing);
            }
            !doc.id.starts_with("managed-settings-mcp") || !matches!(doc.object(), Ok(None))
        });
        // Two scopes can coincide when starting at the configuration home. Do not imply
        // that a write to the shared path can change only one of those scopes.
        let user = roots.config.join("settings.json");
        if user == project.shared_settings() {
            for doc in &mut docs {
                if doc.kind == Settings && doc.path == user {
                    doc.write_target = false;
                }
            }
        }
        Self {
            project,
            generation,
            docs,
            state,
            providers: providers::Library::load(roots.config.join("claude-ctl/providers.json")),
            managed_directory_read,
        }
    }

    pub(crate) fn document(&self, id: &str) -> Result<&Document> {
        self.docs
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| Error::new("blocked", "Unknown configuration scope."))
    }

    pub(crate) fn snapshot(&self, roots: &Roots) -> Snapshot {
        let trust = preview::trust(self, roots);
        let mut notices = Vec::new();
        if self.project.git_unknown {
            notices.push("gitRootUnknown");
        }
        if !self.managed_directory_read {
            notices.push("managedDirectoryUnreadable");
        }
        if roots.config.join("settings.json") == self.project.shared_settings() {
            notices.push("sharedUserSettingsPath");
        }
        if self
            .docs
            .iter()
            .any(|d| d.scope == Scope::LegacyLocal && d.file.value().is_some())
        {
            notices.push("legacyLocal");
        }
        if self
            .docs
            .iter()
            .any(|d| d.id.starts_with("ancestor-mcp-") && d.file.value().is_some())
        {
            notices.push("projectMcpAncestors");
        }
        if self
            .settings()
            .filter_map(|d| d.file.value())
            .any(|settings| {
                settings.get("allowedMcpServers").is_some()
                    || settings.get("deniedMcpServers").is_some()
                    || settings.get("strictPluginOnlyCustomization").is_some()
            })
        {
            notices.push("mcpPolicyPresent");
        }
        let settings = preview::settings(self, roots, trust);
        let permissions = preview::permissions(self, roots, trust);
        let mcp = preview::mcp(self, roots, trust);
        Snapshot {
            generation: self.generation,
            cli_version: SUPPORTED_CLI,
            project: self.project.launch.to_string_lossy().into_owned(),
            git_root: self
                .project
                .git_root
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            config_dir: roots.config.to_string_lossy().into_owned(),
            state_key: self.project.state_key.clone(),
            trust,
            notices,
            definitions: schema::DEFINITIONS,
            sources: self.docs.iter().map(Document::source).collect(),
            settings,
            permissions,
            mcp,
            hook_events: schema::HOOK_EVENTS,
            hook_types: schema::HOOK_TYPES,
            providers: self.providers.catalogue(self),
        }
    }

    pub(crate) fn settings(&self) -> impl DoubleEndedIterator<Item = &Document> {
        self.docs.iter().filter(|d| d.kind == Kind::Settings)
    }
    pub(crate) fn incomplete_settings(&self) -> bool {
        !self.managed_directory_read
            || self.project.git_unknown
            || self.settings().any(|d| d.object().is_err())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Present,
    Missing,
    Invalid,
    Unreadable,
    Blocked,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    id: String,
    kind: Kind,
    scope: Scope,
    path: String,
    prefix: Vec<String>,
    status: Status,
    issue: Option<String>,
    writable: bool,
    data: Option<Map<String, Value>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub generation: u64,
    cli_version: &'static str,
    pub project: String,
    git_root: Option<String>,
    state_key: Option<String>,
    config_dir: String,
    definitions: &'static [schema::Definition],
    sources: Vec<Source>,
    notices: Vec<&'static str>,
    trust: preview::Trust,
    permissions: Vec<preview::PermissionRow>,
    settings: Vec<preview::SettingPreview>,
    hook_events: &'static [&'static str],
    hook_types: &'static [&'static str],
    mcp: Vec<preview::McpRow>,
    providers: providers::Catalogue,
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn project_mcp_discovery_excludes_the_filesystem_root() {
        let launch = Path::new("/tmp/example/project");
        assert_eq!(
            project_mcp_dirs(launch).collect::<Vec<_>>(),
            vec![Path::new("/tmp"), Path::new("/tmp/example"), launch]
        );
        assert!(project_mcp_dirs(Path::new("/")).next().is_none());
    }
}
