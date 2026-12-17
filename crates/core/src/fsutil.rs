//! Careful file operations: moving skills without losing them (RS-01, RS-02,
//! RS-03) and editing configuration files atomically (RS-04, RS-05, RS-06).

use crate::error::{Error, Result};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// True when something (file, folder or link, even a dangling one) is at `p`.
pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// Moves a skill folder or link from `from` to `to`. Links are moved as
/// links. Never overwrites: an existing `to` is a [`Error::Conflict`].
pub fn move_entry(from: &Path, to: &Path) -> Result<()> {
    if !exists(from) {
        return Err(Error::NotFound(from.to_path_buf()));
    }
    if exists(to) {
        return Err(Error::Conflict(to.to_path_buf()));
    }
    if let Some(parent) = to.parent() {
        create_private_dir(parent)?;
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        // Different file systems: copy, then remove the source.
        Err(e) if e.raw_os_error() == Some(18) => {
            copy_tree(from, to)?;
            remove_tree(from)
        }
        Err(e) => Err(Error::io(from, e)),
    }
}

/// Copies a tree preserving symlinks as symlinks and file permissions.
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(from).map_err(|e| Error::io(from, e))?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(from).map_err(|e| Error::io(from, e))?;
        std::os::unix::fs::symlink(&target, to).map_err(|e| Error::io(to, e))?;
    } else if meta.is_dir() {
        fs::create_dir(to).map_err(|e| Error::io(to, e))?;
        for entry in fs::read_dir(from).map_err(|e| Error::io(from, e))? {
            let entry = entry.map_err(|e| Error::io(from, e))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::set_permissions(to, meta.permissions()).map_err(|e| Error::io(to, e))?;
    } else {
        fs::copy(from, to).map_err(|e| Error::io(from, e))?;
    }
    Ok(())
}

fn remove_tree(p: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(p).map_err(|e| Error::io(p, e))?;
    if meta.is_dir() {
        fs::remove_dir_all(p).map_err(|e| Error::io(p, e))
    } else {
        fs::remove_file(p).map_err(|e| Error::io(p, e))
    }
}

/// Creates `dir` (and parents) readable only by the user.
pub fn create_private_dir(dir: &Path) -> Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| Error::io(dir, e))
}

/// Writes `contents` to `path` atomically, keeping the file's permissions.
/// When `backup_dir` is given and the file exists, a copy of the previous
/// version is kept there first, with the same permissions (RS-05, RS-06),
/// and its path is returned.
pub fn atomic_write(path: &Path, contents: &str, backup_dir: Option<&Path>) -> Result<Option<PathBuf>> {
    // A read-only file is the user's choice: never replace it behind their back.
    if fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
        return Err(Error::io(path, std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
    }
    let mode = fs::metadata(path).map(|m| m.permissions().mode() & 0o7777).unwrap_or(0o600);
    let mut kept = None;
    if let (Some(dir), true) = (backup_dir, path.exists()) {
        create_private_dir(dir)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f");
        let backup = free_path(dir, &format!("{name}.{stamp}"));
        fs::copy(path, &backup).map_err(|e| Error::io(&backup, e))?;
        fs::set_permissions(&backup, fs::Permissions::from_mode(mode)).map_err(|e| Error::io(&backup, e))?;
        kept = Some(backup);
    }
    let parent = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    let tmp = parent.join(format!(
        ".{}.skills-control.tmp",
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    ));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&tmp)
        .map_err(|e| Error::io(&tmp, e))?;
    f.write_all(contents.as_bytes()).map_err(|e| Error::io(&tmp, e))?;
    f.sync_all().map_err(|e| Error::io(&tmp, e))?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).map_err(|e| Error::io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        Error::io(path, e)
    })?;
    Ok(kept)
}

/// Outcome of [`edit_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Unchanged,
    /// Written; `backup` is the copy of the previous version, if one was kept.
    Written { backup: Option<PathBuf> },
}

impl Edit {
    pub fn changed(&self) -> bool {
        matches!(self, Edit::Written { .. })
    }
}

/// Reads `path` (empty string when missing), applies `edit`, and writes the
/// result atomically. If the file changed on disk while editing, it is read
/// again and `edit` re-applied, so a harness rewriting its own config is not
/// overwritten with stale content (RS-05). Returns whether anything changed
/// and where the previous version was backed up.
pub fn edit_file(
    path: &Path,
    backup_dir: Option<&Path>,
    mut edit: impl FnMut(&str) -> Result<String>,
) -> Result<Edit> {
    for _ in 0..3 {
        let before = read_optional(path)?;
        let after = edit(&before)?;
        if after == before {
            return Ok(Edit::Unchanged);
        }
        if read_optional(path)? != before {
            continue;
        }
        let backup = atomic_write(path, &after, backup_dir)?;
        return Ok(Edit::Written { backup });
    }
    Err(Error::Message(format!("{} cambia mientras se edita", path.display())))
}

/// File contents, or an empty string when it does not exist.
pub fn read_optional(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(Error::io(path, e)),
    }
}

/// Unique path `dir/name`, adding `.1`, `.2`… when taken.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let mut candidate = dir.join(name);
    let mut n = 1;
    while exists(&candidate) {
        candidate = dir.join(format!("{name}.{n}"));
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_keeps_symlinks_as_links_and_never_overwrites() {
        let t = tempfile::tempdir().unwrap();
        let target = t.path().join("real");
        fs::create_dir(&target).unwrap();
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let dest = t.path().join("moved/link");
        move_entry(&link, &dest).unwrap();
        assert!(fs::symlink_metadata(&dest).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(&dest).unwrap(), target);
        assert!(target.is_dir());
        fs::create_dir(&link).unwrap();
        assert!(matches!(move_entry(&link, &dest), Err(Error::Conflict(_))));
        assert!(link.is_dir() && dest.exists());
    }

    #[test]
    fn atomic_write_keeps_mode_and_backup() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("settings.json");
        fs::write(&f, "old").unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).unwrap();
        let kept = atomic_write(&f, "new", Some(&t.path().join("bk"))).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "new");
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        let backups: Vec<_> = fs::read_dir(t.path().join("bk")).unwrap().flatten().collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(kept.as_deref(), Some(backups[0].path().as_path()));
        assert_eq!(fs::read_to_string(backups[0].path()).unwrap(), "old");
        assert_eq!(backups[0].metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn edit_file_reports_no_change() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("c");
        fs::write(&f, "x").unwrap();
        assert_eq!(edit_file(&f, None, |s| Ok(s.to_string())).unwrap(), Edit::Unchanged);
        assert!(edit_file(&f, None, |s| Ok(format!("{s}y"))).unwrap().changed());
        assert_eq!(fs::read_to_string(&f).unwrap(), "xy");
    }
}
