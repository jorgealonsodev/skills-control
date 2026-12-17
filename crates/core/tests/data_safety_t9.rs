//! T9 review advisories (review-172f94370e29fc2e): a partial cross-device
//! move keeps the full copy recorded (R4-003), a failed conflict choice
//! loses and hides no copy (R4-001/R3-003), resolving keeps pending undo
//! changes (R3-002), and legacy migration is best effort (R1-002/R3-001/R4-002).
mod common;
use common::*;
use serde_json::Value;
use skills_control_core::engine::Keep;
use skills_control_core::Engine;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

const HOME_A: &str = "~/.claude/skills/a";
const HOME_B: &str = "~/.claude/skills/b";
const STORED: &str = "~/.local/share/skills-control/disabled/claude/a";
const STORED_1: &str = "~/.local/share/skills-control/disabled/claude/a.1";
const STATE: &str = "~/.local/state/skills-control/state.json";
const PI: &str = "~/.pi/agent/settings.json";
const ONE_LINE: &str = "{\"theme\":\"dark\"}";

fn chmod(p: &Path, mode: u32) {
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

/// True when permissions are enforced (not root): `dir` is 0555 then.
fn enforced(dir: &Path) -> bool {
    chmod(dir, 0o555);
    let probe = dir.join("probe");
    if fs::write(&probe, "").is_ok() {
        let _ = fs::remove_file(&probe);
        chmod(dir, 0o755);
        return false;
    }
    true
}

fn md(h: &Home, rel: &str) -> String {
    h.read(&format!("{rel}/SKILL.md"))
}

fn moved_to(h: &Home) -> Vec<String> {
    let s: Value = serde_json::from_str(&h.read(STATE)).unwrap();
    s["moved"].as_array().unwrap().iter().map(|m| m["to"].as_str().unwrap().to_string()).collect()
}

#[test]
fn partial_cross_device_move_keeps_the_full_copy_recorded() {
    let h = Home::new();
    let Ok(data) = tempfile::tempdir_in("/dev/shm") else { return };
    if fs::metadata(data.path()).unwrap().dev() == fs::metadata(h.root()).unwrap().dev() {
        return; // no second file system here
    }
    let mut env = h.env();
    env.data_dir = data.path().to_path_buf();
    h.skill("~/.claude/skills", "a", "Original.");
    h.write("~/.claude/skills/a/sub/x", "x");
    if !enforced(&h.p("~/.claude/skills/a/sub")) {
        return;
    }
    let mut e = Engine::new(env.clone()).unwrap();
    e.set_checked(&ids(&["claude"])).unwrap();
    let r = e.apply(&ids(&["a"]), false);
    chmod(&h.p("~/.claude/skills/a/sub"), 0o755);
    let full = env.disabled_dir().join("claude/a");
    if full.join("sub").is_dir() {
        chmod(&full.join("sub"), 0o755); // so the temp dir can be removed
    }
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    let err = &r.failures[0].error;
    assert!(err.contains("incompleto") && err.contains(&full.display().to_string()), "{err}");
    assert!(full.join("SKILL.md").is_file() && full.join("sub/x").is_file(), "full copy kept");
    assert!(moved_to(&h).contains(&full.display().to_string()), "full copy recorded");
    assert_eq!(count_rows(&r.overview, "a"), 1, "still listed");
}

fn reinstalled(skills: &[&str]) -> (Home, Engine) {
    let h = Home::new();
    for s in skills {
        h.skill("~/.claude/skills", s, "Original.");
    }
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(skills), false).failures.is_empty());
    for s in skills {
        h.skill("~/.claude/skills", s, "Reinstalled.");
    }
    (h, e)
}

#[test]
fn keep_disabled_failing_midway_loses_no_copy_and_names_both() {
    let (h, mut e) = reinstalled(&["a"]);
    // The stored copy cannot leave its folder: the last step fails.
    if !enforced(&h.p(STORED)) {
        return;
    }
    let r = e.resolve_conflict("a", "claude", Keep::Disabled);
    chmod(&h.p(STORED), 0o755);
    assert_eq!((r.applied, r.failures.len()), (0, 1), "{:?}", r.failures);
    let err = &r.failures[0].error;
    assert!(err.contains(HOME_A) && err.contains(STORED), "{err}");
    assert!(md(&h, HOME_A).contains("Reinstalled"), "put back");
    assert!(md(&h, STORED).contains("Original"));
    assert!(!h.p(STORED_1).exists());
    assert!(moved_to(&h).contains(&h.p(STORED).display().to_string()), "still recorded");
    assert_eq!(e.apply(&ids(&["a"]), true).conflicts.len(), 1, "still offered");
}

#[test]
fn resolving_keeps_the_pending_changes_of_a_failed_undo() {
    let (h, mut e) = reinstalled(&["a", "b"]);
    let r = e.undo();
    assert_eq!(r.conflicts.len(), 2, "{:?}", r.conflicts);
    let r = e.resolve_conflict("a", "claude", Keep::Current);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    // b's place is free again (test fake home): its revert can now be undone.
    fs::remove_dir_all(h.p(HOME_B)).unwrap();
    let r = e.undo();
    assert!(r.failures.is_empty() && r.conflicts.is_empty(), "{:?} {:?}", r.failures, r.conflicts);
    assert!(md(&h, HOME_B).contains("Original"), "b's pending change stayed undoable");
    assert!(md(&h, HOME_A).contains("Reinstalled"));
    assert!(md(&h, STORED).contains("Original"), "never deleted");
}

#[test]
fn legacy_migration_is_best_effort_and_reuses_its_backup() {
    let h = Home::new();
    h.skill("~/.pi/agent/skills", "s1", "Mine.");
    h.write(PI, ONE_LINE);
    h.checked(&["pi"]).apply(&ids(&["s1"]), false);
    let mut s: Value = serde_json::from_str(&h.read(STATE)).unwrap();
    let restore = &mut s["lastAction"]["changes"][0]["created"]["restore"];
    fs::remove_file(restore["backup"].as_str().unwrap()).unwrap();
    let r = restore.as_object_mut().unwrap();
    r.remove("backup");
    r.remove("beforeSha256");
    r.insert("before".into(), Value::String(ONE_LINE.into()));
    h.write(STATE, &s.to_string());
    chmod(&h.p(STATE), 0o444);
    let antes = || {
        fs::read_dir(h.p("~/.local/share/skills-control/config-backups"))
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().contains(".antes"))
            .count()
    };
    for _ in 0..3 {
        let mut e = Engine::new(h.env()).expect("an unwritable state.json never fails the load");
        assert!(e.overview(None).can_undo, "migrated registry kept in memory");
    }
    assert_eq!(antes(), 1, "one copy, reused on every launch");
    let r = h.engine().undo();
    chmod(&h.p(STATE), 0o644);
    assert_eq!(h.read(PI), ONE_LINE, "{:?}", r.failures);
}
