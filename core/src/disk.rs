use crate::{ConflictReason, Error, Result};
use serde_json::Value;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;

pub(crate) const MAX_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn parse(text: &str) -> Result<Value> {
    serde_json::from_str(text).map_err(|e| {
        // Parser messages may contain literal values. Never put those on IPC or in logs.
        Error::new(
            "invalidJson",
            format!("Invalid JSON (line {}, column {}).", e.line(), e.column()),
        )
    })
}

pub(crate) fn parse_object(text: &str) -> Result<Value> {
    let value = parse(text)?;
    if !value.is_object() {
        return Err(Error::new(
            "invalidJson",
            "Expected a JSON object (line 1, column 1).",
        ));
    }
    Ok(value)
}

// Do not follow links in a project-controlled path, or read devices, pipes, or hard links.
pub(crate) fn checked_path(path: &Path) -> Result<Option<Metadata>> {
    let mut chain: Vec<_> = path.ancestors().collect();
    chain.reverse();
    let mut last = None;
    for part in chain {
        match fs::symlink_metadata(part) {
            Ok(meta) => {
                if is_link(&meta) || (part != path && !meta.is_dir()) {
                    return Err(Error::new(
                        "blocked",
                        "A path component is a link or is not a directory.",
                    ));
                }
                last = Some(meta);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::io("Cannot inspect path", &e)),
        }
    }
    Ok(last)
}

#[cfg(windows)]
pub(crate) fn is_link(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
pub(crate) fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn is_regular(meta: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return false;
        }
    }
    meta.is_file() && !is_link(meta)
}

pub(crate) struct FileContents {
    pub text: String,
    tag: FileTag,
    permissions: fs::Permissions,
}

#[derive(PartialEq, Eq)]
struct FileTag {
    modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

fn tag(meta: &Metadata) -> FileTag {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    FileTag {
        modified: meta.modified().ok(),
        #[cfg(unix)]
        device: meta.dev(),
        #[cfg(unix)]
        inode: meta.ino(),
    }
}

pub(crate) fn read(path: &Path, limit: usize) -> Result<Option<FileContents>> {
    let Some(initial) = checked_path(path)? else {
        return Ok(None);
    };
    if !is_regular(&initial) {
        return Err(Error::new(
            "blocked",
            "Not a regular, unlinked configuration file.",
        ));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options
        .open(path)
        .map_err(|e| Error::io("Cannot open file", &e))?;
    let meta = file
        .metadata()
        .map_err(|e| Error::io("Cannot inspect file", &e))?;
    if !is_regular(&meta) || tag(&meta) != tag(&initial) {
        return Err(Error::conflict_because(ConflictReason::FileMetadata).at(path));
    }
    if meta.len() > limit as u64 {
        return Err(Error::new(
            "unreadable",
            "File exceeds the local editor's size limit.",
        ));
    }
    let mut bytes = Vec::new();
    (&file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::io("Cannot read file", &e))?;
    let end = file
        .metadata()
        .map_err(|e| Error::io("Cannot inspect file", &e))?;
    if tag(&end) != tag(&meta) || end.len() != bytes.len() as u64 {
        return Err(Error::conflict_because(ConflictReason::FileRead).at(path));
    }
    if bytes.len() > limit {
        return Err(Error::new(
            "unreadable",
            "File exceeds the local editor's size limit.",
        ));
    }
    let text = String::from_utf8(bytes).map_err(|e| {
        let index = e.utf8_error().valid_up_to();
        let bytes = &e.as_bytes()[..index];
        let line = bytes.iter().filter(|&&b| b == b'\n').count() + 1;
        let column = bytes.iter().rev().take_while(|&&b| b != b'\n').count() + 1;
        Error::new(
            "invalidJson",
            format!("Invalid UTF-8 (line {line}, column {column})."),
        )
    })?;
    Ok(Some(FileContents {
        text,
        tag: tag(&meta),
        permissions: meta.permissions(),
    }))
}

pub(crate) fn unchanged(path: &Path, loaded: Option<&FileContents>) -> Result<()> {
    let conflict = |reason| Error::conflict_because(reason).at(path);
    let actual = read(path, MAX_BYTES).map_err(|_| conflict(ConflictReason::FileRead))?;
    match (loaded, actual) {
        (None, None) => Ok(()),
        (Some(old), Some(now)) if old.text == now.text => {
            if old.tag == now.tag && old.permissions == now.permissions {
                Ok(())
            } else {
                Err(conflict(ConflictReason::FileMetadata))
            }
        }
        _ => Err(conflict(ConflictReason::FileContents)),
    }
}

fn create_parents(path: &Path) -> Result<()> {
    if checked_path(path)?.is_some_and(|meta| meta.is_dir()) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        create_parents(parent)?;
    }
    match fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && checked_path(path)?.is_some_and(|meta| meta.is_dir()) =>
        {
            Ok(())
        }
        Err(e) => Err(Error::io("Cannot create configuration directory", &e)),
    }
}

pub(crate) fn check_private(path: &Path, directory: bool) -> Result<()> {
    let Some(meta) = checked_path(path)? else {
        return Ok(());
    };
    if (directory && !meta.is_dir()) || (!directory && !is_regular(&meta)) {
        return Err(Error::new("blocked", "Expected a private directory or regular file."));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid takes no arguments.
        if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(Error::new(
                "blocked",
                "The provider store must be owned by the current user and not accessible to other users.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn create_private_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_parents(parent)?;
    }
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    match builder.create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(Error::io("Cannot create the provider directory", &e)),
    }
    check_private(path, true)
}

// Lock a stable private file, not the JSON inode that atomic replacement changes.
// This serializes cooperating app instances, not writes by the CLI or other editors.
pub(crate) fn lock_private(path: &Path) -> Result<File> {
    check_private(path, false)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|e| Error::io("Cannot open provider lock", &e))?;
    let opened = file.metadata().map_err(|e| Error::io("Cannot inspect provider lock", &e))?;
    check_private(path, false)?;
    if !is_regular(&opened) || !checked_path(path)?.is_some_and(|m| tag(&m) == tag(&opened)) {
        return Err(Error::conflict_because(ConflictReason::FileMetadata).at(path));
    }
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(Error::new("providerBusy", "Another app window is updating providers. Reload and try again.")),
        Err(fs::TryLockError::Error(e)) => Err(Error::io("Cannot lock provider records", &e)),
    }
}

pub(crate) fn store(path: &Path, loaded: Option<&FileContents>, text: &str) -> Result<()> {
    write(path, loaded, text, false)
}

pub(crate) fn store_private(path: &Path, loaded: Option<&FileContents>, text: &str) -> Result<()> {
    write(path, loaded, text, true)
}

fn write(path: &Path, loaded: Option<&FileContents>, text: &str, private: bool) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::new("blocked", "Missing destination directory."))?;
    create_parents(parent)?;
    let mut out =
        NamedTempFile::new_in(parent).map_err(|e| Error::io("Cannot create temporary file", &e))?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        out.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| Error::io("Cannot restrict file permissions", &e))?;
    }
    out.write_all(text.as_bytes())
        .map_err(|e| Error::io("Cannot write temporary file", &e))?;
    if let Some(old) = loaded.filter(|_| !private || cfg!(not(unix))) {
        out.as_file()
            .set_permissions(old.permissions.clone())
            .map_err(|e| Error::io("Cannot preserve file permissions", &e))?;
    }
    out.as_file()
        .sync_all()
        .map_err(|e| Error::io("Cannot synchronize temporary file", &e))?;
    unchanged(path, loaded)?;
    let result = if loaded.is_some() {
        out.persist(path)
    } else {
        out.persist_noclobber(path)
    };
    result.map_err(|e| {
        if e.error.kind() == io::ErrorKind::AlreadyExists {
            Error::conflict_because(ConflictReason::FileContents).at(path)
        } else {
            Error::io("Cannot replace configuration file", &e.error).at(path)
        }
    })?;
    // Replacement has already happened; do not report a failed save if directory sync is unsupported.
    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub(crate) fn writable(path: &Path) -> bool {
    for part in path.ancestors() {
        match checked_path(part) {
            Ok(Some(meta)) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    // SAFETY: getuid has no preconditions or parameters.
                    let uid = unsafe { libc::getuid() };
                    if uid != 0 && meta.uid() != uid {
                        return false;
                    }
                }
                if meta.permissions().readonly() {
                    return false;
                }
                if meta.is_dir() {
                    return true;
                }
            }
            Ok(None) => {}
            Err(_) => return false,
        }
    }
    false
}
