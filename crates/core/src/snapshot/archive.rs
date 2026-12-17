//! The `.tar.zst` file: `manifest.json` then `blobs/<sha256>`, each content
//! once. Written to a temporary name, re-read and verified, then renamed
//! (RS-08). Reading always verifies every blob against its SHA-256.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Dir,
    Link,
}

/// One entry inside a skill folder; `path` is relative to the skill root.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub kind: Kind,
    pub mode: u32,
    /// Content (files, and links that point to a file: RS-09).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// One skill entry of one harness. Paths use `~/` for the home.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillRecord {
    pub id: String,
    /// Where it was (in `disabled/` when moved out).
    pub path: String,
    /// Where it is when enabled.
    pub home_path: String,
    pub enabled: bool,
    /// The skill itself is a link: its target. `files` then hold the
    /// target's content (RS-09).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_target: Option<String>,
    /// SHA-256 of the canonical listing (`link_target` + `files`).
    pub hash: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HarnessRecord {
    pub id: String,
    pub label: String,
    pub skills: Vec<SkillRecord>,
}

/// Claude Code plugin flag only; never its files (RF-18).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginRecord {
    pub key: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub created_at: String,
    pub automatic: bool,
    /// The "Estado inicial" copy of the first launch (T10); absent in
    /// older archives.
    #[serde(default)]
    pub initial: bool,
    pub harnesses: Vec<HarnessRecord>,
    pub plugins: Vec<PluginRecord>,
    /// SHA-256 → size of every stored blob.
    pub blobs: BTreeMap<String, u64>,
}

pub fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn damaged(path: &Path, why: impl std::fmt::Display) -> Error {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Error::Message(format!("La copia {name} está dañada ({why}); no se ha cambiado nada."))
}

/// A verified snapshot in memory.
pub struct Loaded {
    pub manifest: Manifest,
    pub blobs: HashMap<String, Vec<u8>>,
}

/// Reads and fully verifies an archive: known format version, every blob
/// named by its SHA-256 and every referenced blob present.
pub fn read(path: &Path) -> Result<Loaded> {
    let f = fs::File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::Message("Esa copia ya no existe.".into()),
        _ => Error::io(path, e),
    })?;
    let dec = zstd::Decoder::new(f).map_err(|e| damaged(path, e))?;
    let mut tar = tar::Archive::new(dec);
    let mut manifest: Option<Manifest> = None;
    let mut blobs = HashMap::new();
    for entry in tar.entries().map_err(|e| damaged(path, e))? {
        let mut entry = entry.map_err(|e| damaged(path, e))?;
        let name = entry.path().map_err(|e| damaged(path, e))?.display().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| damaged(path, e))?;
        if name == "manifest.json" {
            manifest = Some(serde_json::from_slice(&bytes).map_err(|e| damaged(path, e))?);
        } else if let Some(sha) = name.strip_prefix("blobs/") {
            if sha256(&bytes) != sha {
                return Err(damaged(path, "un fichero no coincide con su suma SHA-256"));
            }
            blobs.insert(sha.to_string(), bytes);
        } else {
            return Err(damaged(path, "contenido inesperado"));
        }
    }
    let manifest = manifest.ok_or_else(|| damaged(path, "falta el manifiesto"))?;
    if manifest.format_version != FORMAT_VERSION {
        return Err(damaged(path, format!("versión de formato {} desconocida", manifest.format_version)));
    }
    for (sha, size) in &manifest.blobs {
        match blobs.get(sha) {
            Some(b) if b.len() as u64 == *size => {}
            _ => return Err(damaged(path, "falta un fichero")),
        }
    }
    Ok(Loaded { manifest, blobs })
}

/// Writes `<dir>/<id>.tar.zst` (0600, dir 0700): temp file, re-read and
/// verify, then rename (RS-08).
pub fn write(dir: &Path, manifest: &Manifest, blobs: &HashMap<String, Vec<u8>>) -> Result<PathBuf> {
    fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| Error::io(dir, e))?;
    let path = dir.join(format!("{}.tar.zst", manifest.id));
    let tmp = dir.join(format!(".{}.tar.zst.tmp", manifest.id));
    let res = write_tmp(&tmp, manifest, blobs).and_then(|()| {
        read(&tmp).map_err(|e| Error::Message(format!("La copia no se pudo verificar tras escribirla: {e}")))?;
        if crate::fsutil::exists(&path) {
            return Err(Error::Conflict(path.clone()));
        }
        fs::rename(&tmp, &path).map_err(|e| Error::io(&path, e))
    });
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map(|()| path)
}

fn write_tmp(tmp: &Path, manifest: &Manifest, blobs: &HashMap<String, Vec<u8>>) -> Result<()> {
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(tmp)
        .map_err(|e| Error::io(tmp, e))?;
    let mut enc = zstd::Encoder::new(file, 3).map_err(|e| Error::io(tmp, e))?;
    enc.include_checksum(true).map_err(|e| Error::io(tmp, e))?;
    let mut tar = tar::Builder::new(enc);
    let json = serde_json::to_vec_pretty(manifest).map_err(|e| Error::Message(e.to_string()))?;
    let mut add = |name: &str, bytes: &[u8]| -> Result<()> {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(0o600);
        h.set_cksum();
        tar.append_data(&mut h, name, bytes).map_err(|e| Error::io(tmp, e))
    };
    add("manifest.json", &json)?;
    for sha in manifest.blobs.keys() {
        let bytes = blobs.get(sha).ok_or_else(|| Error::Message(format!("falta el contenido {sha}")))?;
        add(&format!("blobs/{sha}"), bytes)?;
    }
    let enc = tar.into_inner().map_err(|e| Error::io(tmp, e))?;
    let mut file = enc.finish().map_err(|e| Error::io(tmp, e))?;
    file.flush().map_err(|e| Error::io(tmp, e))?;
    file.sync_all().map_err(|e| Error::io(tmp, e))
}

/// Reads only the manifest (listing). Full verification happens before
/// any diff or restore.
pub fn read_manifest(path: &Path) -> Result<Manifest> {
    let f = fs::File::open(path).map_err(|e| Error::io(path, e))?;
    let dec = zstd::Decoder::new(f).map_err(|e| damaged(path, e))?;
    let mut tar = tar::Archive::new(dec);
    let mut entries = tar.entries().map_err(|e| damaged(path, e))?;
    let mut first = entries.next().ok_or_else(|| damaged(path, "vacía"))?.map_err(|e| damaged(path, e))?;
    let mut bytes = Vec::new();
    first.read_to_end(&mut bytes).map_err(|e| damaged(path, e))?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|e| damaged(path, e))?;
    if m.format_version != FORMAT_VERSION {
        return Err(damaged(path, "versión de formato desconocida"));
    }
    Ok(m)
}
