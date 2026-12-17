//! Reading a skill folder into manifest entries plus blobs, and writing it
//! back byte-identical. Links stay links (RS-09); nothing is overwritten.

use super::archive::{sha256, FileEntry, Kind};
use crate::error::{Error, Result};
use crate::fsutil;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// A skill folder as stored: its link target when the skill itself is a
/// link, and the entries of its content (root first, `""`).
#[derive(Debug, Clone)]
pub struct Captured {
    pub link_target: Option<String>,
    pub files: Vec<FileEntry>,
}

impl Captured {
    pub fn hash(&self) -> String {
        hash_of(&self.link_target, &self.files)
    }
}

pub fn hash_of(link_target: &Option<String>, files: &[FileEntry]) -> String {
    let json = serde_json::to_vec(&(link_target, files)).unwrap_or_default();
    sha256(&json)
}

fn mode_of(m: &fs::Metadata) -> u32 {
    m.permissions().mode() & 0o7777
}

/// Reads the skill at `path`. Blobs are added to `blobs` once per content.
pub fn capture(path: &Path, blobs: &mut HashMap<String, Vec<u8>>) -> Result<Captured> {
    let meta = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    let link_target = if meta.file_type().is_symlink() {
        Some(fs::read_link(path).map_err(|e| Error::io(path, e))?.to_string_lossy().into_owned())
    } else {
        None
    };
    let mut files = Vec::new();
    // For a link, the content of its target (if it still exists).
    if let Ok(real) = fs::metadata(path) {
        if real.is_dir() {
            files.push(FileEntry { path: String::new(), kind: Kind::Dir, mode: mode_of(&real), sha256: None, target: None });
            walk(path, "", &mut files, blobs)?;
        }
    }
    Ok(Captured { link_target, files })
}

fn walk(dir: &Path, rel: &str, files: &mut Vec<FileEntry>, blobs: &mut HashMap<String, Vec<u8>>) -> Result<()> {
    let mut children: Vec<_> = fs::read_dir(dir).map_err(|e| Error::io(dir, e))?.flatten().collect();
    children.sort_by_key(|e| e.file_name());
    for child in children {
        let p = child.path();
        let name = child.file_name().to_string_lossy().into_owned();
        let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let meta = fs::symlink_metadata(&p).map_err(|e| Error::io(&p, e))?;
        let mut add_blob = |bytes: Vec<u8>| {
            let sha = sha256(&bytes);
            blobs.entry(sha.clone()).or_insert(bytes);
            sha
        };
        if meta.file_type().is_symlink() {
            let target = fs::read_link(&p).map_err(|e| Error::io(&p, e))?.to_string_lossy().into_owned();
            // A copy of what it points to, in case it disappears (RS-09).
            let sha = match fs::metadata(&p) {
                Ok(m) if m.is_file() => Some(add_blob(fs::read(&p).map_err(|e| Error::io(&p, e))?)),
                _ => None,
            };
            files.push(FileEntry { path: rel, kind: Kind::Link, mode: 0o777, sha256: sha, target: Some(target) });
        } else if meta.is_dir() {
            files.push(FileEntry { path: rel.clone(), kind: Kind::Dir, mode: mode_of(&meta), sha256: None, target: None });
            walk(&p, &rel, files, blobs)?;
        } else if meta.is_file() {
            let sha = add_blob(fs::read(&p).map_err(|e| Error::io(&p, e))?);
            files.push(FileEntry { path: rel, kind: Kind::File, mode: mode_of(&meta), sha256: Some(sha), target: None });
        }
    }
    Ok(())
}

/// Recreates a stored skill at `at`, which must not exist. A stored link is
/// recreated as a link; if its target is gone, the target is rebuilt from
/// the stored copy first.
pub fn materialize(at: &Path, link_target: &Option<String>, files: &[FileEntry], blobs: &HashMap<String, Vec<u8>>) -> Result<()> {
    if fsutil::exists(at) {
        return Err(Error::Conflict(at.to_path_buf()));
    }
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    match link_target {
        Some(t) => {
            let target = resolve(at, t);
            if !fsutil::exists(&target) && !files.is_empty() {
                write_tree(&target, files, blobs)?;
            }
            std::os::unix::fs::symlink(t, at).map_err(|e| Error::io(at, e))
        }
        None => write_tree(at, files, blobs),
    }
}

/// Where a link's target is, relative targets taken from the link's folder.
pub fn resolve(link: &Path, target: &str) -> PathBuf {
    let t = Path::new(target);
    if t.is_absolute() {
        t.to_path_buf()
    } else {
        link.parent().unwrap_or(Path::new("/")).join(t)
    }
}

fn write_tree(root: &Path, files: &[FileEntry], blobs: &HashMap<String, Vec<u8>>) -> Result<()> {
    if let Some(parent) = root.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let mut dirs = Vec::new();
    for f in files {
        let p = if f.path.is_empty() { root.to_path_buf() } else { root.join(&f.path) };
        match f.kind {
            Kind::Dir => {
                fs::create_dir(&p).map_err(|e| Error::io(&p, e))?;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).map_err(|e| Error::io(&p, e))?;
                dirs.push((p, f.mode));
            }
            Kind::Link => {
                let t = f.target.as_deref().unwrap_or_default();
                std::os::unix::fs::symlink(t, &p).map_err(|e| Error::io(&p, e))?;
            }
            Kind::File => {
                let sha = f.sha256.as_deref().unwrap_or_default();
                let bytes = blobs.get(sha).ok_or_else(|| Error::Message(format!("falta el contenido de {}", f.path)))?;
                let mut out = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&p)
                    .map_err(|e| Error::io(&p, e))?;
                out.write_all(bytes).map_err(|e| Error::io(&p, e))?;
                fs::set_permissions(&p, fs::Permissions::from_mode(f.mode)).map_err(|e| Error::io(&p, e))?;
            }
        }
    }
    // Folder modes last, deepest first, so a read-only folder can be filled.
    for (p, mode) in dirs.into_iter().rev() {
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).map_err(|e| Error::io(&p, e))?;
    }
    Ok(())
}
