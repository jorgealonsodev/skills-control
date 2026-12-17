//! RS-06 / RS-07 (S8): config files may hold tokens; state.json must never
//! copy their contents, and undo still gives the bytes back (criterion 2).
mod common;
use common::*;

const PI: &str = "~/.pi/agent/settings.json";
const STATE: &str = "~/.local/state/skills-control/state.json";
const SECRET: &str = "sk-secret-123";

#[test]
fn state_never_holds_config_contents() {
    let h = Home::new();
    for id in ["s1", "s2"] {
        h.skill("~/.pi/agent/skills", id, "Mine.");
    }
    // One-line JSON: the writer reformats it, so undo needs the old bytes.
    h.write(PI, &format!("{{\"theme\":\"dark\",\"token\":\"{SECRET}\"}}"));
    let before = tree(h.root());
    let mut e = h.checked(&["pi"]);
    let r = e.apply(&ids(&["s1", "s2"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(!h.read(STATE).contains(SECRET), "state.json copies a token");
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(!h.read(STATE).contains(SECRET), "state.json copies a token");
    assert_eq!(tree(h.root()), before, "bytes identical");
}

/// State saved by older versions kept the previous text: it still loads and
/// is used, but is never written again.
#[test]
fn old_restore_before_loads_but_is_not_written() {
    use skills_control_core::harness::Restore;
    let old = format!("{{\"before\":\"{SECRET}\",\"afterSha256\":\"x\"}}");
    let r: Restore = serde_json::from_str(&old).unwrap();
    assert_eq!(r.before.as_deref(), Some(SECRET));
    assert!(!serde_json::to_string(&r).unwrap().contains(SECRET));
}

/// A backup that no longer holds the previous version is not written back:
/// undo only removes the entry (RS-04).
#[test]
fn changed_backup_falls_back_to_entry_removal() {
    let h = Home::new();
    h.skill("~/.pi/agent/skills", "s1", "Mine.");
    let original = format!("{{\"theme\":\"dark\",\"token\":\"{SECRET}\"}}");
    h.write(PI, &original);
    let mut e = h.checked(&["pi"]);
    assert!(e.apply(&ids(&["s1"]), false).failures.is_empty());
    let dir = h.root().join(".local/share/skills-control/config-backups");
    for b in std::fs::read_dir(&dir).unwrap().flatten() {
        std::fs::write(b.path(), "{}").unwrap();
    }
    assert!(e.undo().failures.is_empty());
    let now = h.read(PI);
    assert_ne!(now, original, "tampered backup was written back");
    assert!(now.contains(SECRET) && !now.contains("s1"), "{now}");
}
