//! Fake home with a fake PATH. Nothing here reads the real home.
#![allow(dead_code)]

use skills_control_core::engine::{Group, Overview, Row};
use skills_control_core::{Engine, Env};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub struct Home {
    pub dir: tempfile::TempDir,
    pub bin: PathBuf,
}

impl Home {
    pub fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("fake-bin");
        fs::create_dir_all(&bin).unwrap();
        Home { dir, bin }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn p(&self, rel: &str) -> PathBuf {
        self.root().join(rel.trim_start_matches("~/"))
    }

    pub fn env(&self) -> Env {
        let mut env = Env::for_home(self.root());
        env.path = Some(self.bin.clone().into_os_string());
        env
    }

    pub fn engine(&self) -> Engine {
        Engine::new(self.env()).unwrap()
    }

    /// Engine with `ids` already checked.
    pub fn checked(&self, ids: &[&str]) -> Engine {
        let mut e = self.engine();
        e.set_checked(&ids.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        e
    }

    pub fn program(&self, name: &str) {
        let p = self.bin.join(name);
        fs::write(&p, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Creates `<dir>/<id>/SKILL.md`.
    pub fn skill(&self, dir: &str, id: &str, description: &str) -> PathBuf {
        let d = self.p(dir).join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("SKILL.md"), format!("---\nname: {id}\ndescription: {description}\n---\nbody\n")).unwrap();
        d
    }

    pub fn write(&self, rel: &str, text: &str) -> PathBuf {
        let f = self.p(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, text).unwrap();
        f
    }

    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.p(rel)).unwrap()
    }
}

pub fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

pub fn row<'a>(o: &'a Overview, id: &str) -> &'a Row {
    o.groups.iter().flat_map(|g| &g.rows).find(|r| r.id == id).unwrap_or_else(|| panic!("no row {id}"))
}

pub fn group_of<'a>(o: &'a Overview, id: &str) -> &'a Group {
    o.groups.iter().find(|g| g.rows.iter().any(|r| r.id == id)).unwrap_or_else(|| panic!("no row {id}"))
}

/// `readOnly` message of harness `id` (unknown config format, RS-04).
pub fn read_only<'a>(o: &'a Overview, id: &str) -> Option<&'a str> {
    o.harnesses.iter().find(|h| h.id == id).unwrap_or_else(|| panic!("no harness {id}")).read_only.as_deref()
}

/// File mode bits of `rel`.
pub fn mode(h: &Home, rel: &str) -> u32 {
    fs::metadata(h.p(rel)).unwrap().permissions().mode() & 0o777
}

pub fn count_rows(o: &Overview, id: &str) -> usize {
    o.groups.iter().flat_map(|g| &g.rows).filter(|r| r.id == id).count()
}

/// Path → (kind, link target) snapshot of a tree, for "exactly as before" checks.
pub fn tree(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, p: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = fs::read_dir(p) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let rel = path.strip_prefix(root).unwrap().to_path_buf();
        if rel.starts_with(".local") || rel.starts_with("fake-bin") {
            continue;
        }
        let md = fs::symlink_metadata(&path).unwrap();
        if md.file_type().is_symlink() {
            out.push((rel, format!("link:{}", fs::read_link(&path).unwrap().display())));
        } else if md.is_dir() {
            out.push((rel, "dir".into()));
            walk(root, &path, out);
        } else {
            out.push((rel, format!("file:{}", fs::read_to_string(&path).unwrap_or_default())));
        }
    }
}
