mod common;
#[path = "snapshot_helpers.rs"]
mod helpers;

use common::*;
use helpers::*;
use skills_control_core::snapshot::Item;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn item(skill: &str, harness: &str) -> Item {
    Item { skill: skill.into(), harness: harness.into() }
}

#[test]
fn empty_name_uses_date_and_time_rf17() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude"]);
    for name in [None, Some(""), Some("   ")] {
        let info = e.snapshot_create(name).unwrap();
        let n = info.name.as_bytes();
        assert_eq!(n.len(), 19, "{:?}", info.name);
        assert!(n[4] == b'-' && n[7] == b'-' && n[10] == b' ' && n[13] == b':' && n[16] == b':', "{:?}", info.name);
        assert!(info.name.starts_with(&info.created_at[..10]), "{info:?}");
        assert!(!info.automatic);
    }
    let named = e.snapshot_create(Some("  antes  ")).unwrap();
    assert_eq!(named.name, "antes");
    // The first-run "Estado inicial" copy (T10) is not one of these.
    let list: Vec<_> = e.snapshots().unwrap().into_iter().filter(|s| !s.initial).collect();
    assert_eq!(list.len(), 4);
    assert_eq!(list[0], named, "newest first");
    // a, b, linked, c, shared
    assert_eq!(named.skill_count, 5);
}

#[test]
fn archive_is_private_and_no_temp_file_remains_rs07_rs08() {
    let h = Home::new();
    fixture(h.root());
    let info = h.checked(&["claude"]).snapshot_create(Some("x")).unwrap();
    let dir = h.p("~/.local/share/skills-control/snapshots");
    assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    let file = archive(h.root(), &info.id);
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let names = names(&dir);
    assert!(names.contains(&format!("{}.tar.zst", info.id)), "{names:?}");
    // Only finished archives (ours and the first-run copy), no temp files.
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().all(|n| n.ends_with(".tar.zst") && !n.starts_with('.')), "{names:?}");
}

#[test]
fn manifest_has_version_and_dedup_blobs_with_sha256_rf18() {
    let h = Home::new();
    fixture(h.root());
    let info = h.checked(&["claude"]).snapshot_create(Some("x")).unwrap();
    let file = archive(h.root(), &info.id);
    let es = entries(&file);
    assert_eq!(es[0].0, "manifest.json");
    let m = manifest(&file);
    assert_eq!(m["formatVersion"], 1);
    let blobs: Vec<&(String, Vec<u8>)> = es.iter().filter(|(n, _)| n.starts_with("blobs/")).collect();
    for (name, bytes) in &blobs {
        assert_eq!(name.trim_start_matches("blobs/"), sha(bytes), "blob named by its SHA-256");
    }
    // `a` is identical in Claude Code and Gentle Shell: stored once.
    let a = sha(skill_md("a").as_bytes());
    assert_eq!(blobs.iter().filter(|(n, _)| n.ends_with(&a)).count(), 1);
    // a, b + run.sh, linked, c, shared → 6 different contents.
    assert_eq!(blobs.len(), 6);
    assert_eq!(es.len(), 7, "manifest + blobs only");
}

#[test]
fn never_stores_config_files_or_plugin_files_rs07_rf18() {
    let h = Home::new();
    fixture(h.root());
    let info = h.checked(&["claude"]).snapshot_create(Some("x")).unwrap();
    for (name, bytes) in entries(&archive(h.root(), &info.id)) {
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(TOKEN), "{name} holds a config token");
        assert!(!text.contains("PLUGIN-BODY"), "{name} holds plugin files");
    }
}

#[test]
fn covers_unchecked_harnesses_and_plugin_flags_rf17_rf18() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude"]);
    let info = e.snapshot_create(None).unwrap();
    // Changes made later in Gentle Shell (unchecked then) show in the diff.
    e.set_checked(&ids(&["claude", "gentle-shell"])).unwrap();
    assert!(e.apply(&ids(&["c"]), false).failures.is_empty());
    assert!(e.set_plugin("fig@mk", false).failures.is_empty());
    let d = e.snapshot_diff(&info.id).unwrap();
    assert_eq!(d.enable, vec![item("c", "Gentle Shell"), item("fig@mk", "Claude Code")]);
    assert!(d.disable.is_empty() && d.missing.is_empty() && d.modified.is_empty() && d.new_since.is_empty(), "{d:?}");
}

#[test]
fn delete_removes_only_the_archive_rf24() {
    let h = Home::new();
    fixture(h.root());
    let before = tree(h.root());
    let mut e = h.checked(&["claude"]);
    let keep = e.snapshot_create(Some("keep")).unwrap();
    let gone = e.snapshot_create(Some("gone")).unwrap();
    e.snapshot_delete(&gone.id).unwrap();
    let left: Vec<_> = e.snapshots().unwrap().into_iter().filter(|s| !s.initial).collect();
    assert_eq!(left, vec![keep]);
    assert!(!archive(h.root(), &gone.id).exists());
    assert_eq!(tree(h.root()), before, "installed skills untouched");
    assert!(e.snapshot_delete(&gone.id).is_err());
    assert!(e.snapshot_delete("../state").is_err(), "ids never escape the folder");
}
