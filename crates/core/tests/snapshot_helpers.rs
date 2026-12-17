//! Shared by the `snapshot_*` tests through `#[path]`. Works on a fake home
//! given as a path; never reads the real home. Built alone it has no tests.
#![allow(dead_code)]

use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const TOKEN: &str = "SECRET-TOKEN-1234";

fn put(root: &Path, rel: &str, text: &str) -> PathBuf {
    let f = root.join(rel);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(&f, text).unwrap();
    f
}

pub fn skill_md(id: &str) -> String {
    format!("---\nname: {id}\ndescription: Skill {id}.\n---\nbody\n")
}

/// Claude Code: a, b, linked (link to ~/src/linked), plugin fig@mk (on).
/// Gentle Shell: a, c, settings with a token. ~/.agents/skills/shared is
/// read by Gentle Shell. `a` has the same content in both harnesses.
pub fn fixture(root: &Path) {
    for id in ["a", "b"] {
        put(root, &format!(".claude/skills/{id}/SKILL.md"), &skill_md(id));
    }
    put(root, ".claude/skills/b/scripts/run.sh", "#!/bin/sh\necho b\n");
    put(root, "src/linked/SKILL.md", &skill_md("linked"));
    std::os::unix::fs::symlink(root.join("src/linked"), root.join(".claude/skills/linked")).unwrap();
    for id in ["a", "c"] {
        put(root, &format!(".gentle-shell/agent/skills/{id}/SKILL.md"), &skill_md(id));
    }
    put(root, ".agents/skills/shared/SKILL.md", &skill_md("shared"));
    put(
        root,
        ".gentle-shell/agent/settings.json",
        &format!("{{\n  // mine\n  \"apiKey\": \"{TOKEN}\",\n  \"skills\": []\n}}\n"),
    );
    put(root, "plugcache/fig/skills/figskill/SKILL.md", "---\nname: figskill\ndescription: Plugin only.\n---\nPLUGIN-BODY\n");
    let install = root.join("plugcache/fig").display().to_string();
    put(root, ".claude/plugins/installed_plugins.json", &format!("{{\"plugins\":{{\"fig@mk\":[{{\"installPath\":\"{install}\"}}]}}}}"));
    put(root, ".claude/settings.json", &format!("{{\n  \"enabledPlugins\": {{\"fig@mk\": true}},\n  \"token\": \"{TOKEN}\"\n}}\n"));
}

pub fn archive(root: &Path, id: &str) -> PathBuf {
    root.join(".local/share/skills-control/snapshots").join(format!("{id}.tar.zst"))
}

/// (name, bytes) of every regular entry, in archive order.
pub fn entries(archive: &Path) -> Vec<(String, Vec<u8>)> {
    let f = fs::File::open(archive).unwrap();
    let mut tar = tar::Archive::new(zstd::Decoder::new(f).unwrap());
    let mut out = Vec::new();
    for e in tar.entries().unwrap() {
        let mut e = e.unwrap();
        let name = e.path().unwrap().display().to_string();
        let mut bytes = Vec::new();
        e.read_to_end(&mut bytes).unwrap();
        out.push((name, bytes));
    }
    out
}

pub fn write_entries(archive: &Path, entries: &[(String, Vec<u8>)]) {
    let f = fs::File::create(archive).unwrap();
    let mut tar = tar::Builder::new(zstd::Encoder::new(f, 3).unwrap().auto_finish());
    for (name, bytes) in entries {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(0o600);
        h.set_cksum();
        tar.append_data(&mut h, name, bytes.as_slice()).unwrap();
    }
    tar.finish().unwrap();
}

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn manifest(archive: &Path) -> serde_json::Value {
    let (_, bytes) = entries(archive).into_iter().find(|(n, _)| n == "manifest.json").unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Files of a directory (no recursion), sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort();
    v
}
