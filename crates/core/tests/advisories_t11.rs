//! T11 review advisories (review-ace2e5430f7e9e76): resolving a conflict
//! merges only the leftovers of a failed undo (R3-merge-unconditional /
//! R4-001), and a failed save of a legacy migration is told (R4-002).
mod common;
use common::*;
use serde_json::Value;
use skills_control_core::engine::Keep;
use skills_control_core::Engine;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const HOME_A: &str = "~/.claude/skills/a";
const HOME_B: &str = "~/.claude/skills/b";
const STATE: &str = "~/.local/state/skills-control/state.json";
const PI: &str = "~/.pi/agent/settings.json";

#[test]
fn resolving_after_a_successful_action_undoes_only_the_choice() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    h.skill("~/.claude/skills", "b", "Original.");
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(&["a", "b"]), false).failures.is_empty());
    h.skill("~/.claude/skills", "a", "Reinstalled.");
    let r = e.resolve_conflict("a", "claude", Keep::Current);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    let r = e.undo();
    assert!(r.failures.is_empty() && r.conflicts.is_empty(), "{:?} {:?}", r.failures, r.conflicts);
    assert!(!h.p(HOME_B).exists(), "b stays disabled");
    assert!(h.read(&format!("{HOME_A}/SKILL.md")).contains("Reinstalled"));
    assert!(!r.overview.can_undo, "the disable of a+b is no longer undoable");
}

#[test]
fn a_failed_migration_save_is_told_at_startup() {
    let h = Home::new();
    h.skill("~/.pi/agent/skills", "s1", "Mine.");
    h.write(PI, "{\"theme\":\"dark\"}");
    h.checked(&["pi"]).apply(&ids(&["s1"]), false);
    let mut s: Value = serde_json::from_str(&h.read(STATE)).unwrap();
    let restore = s["lastAction"]["changes"][0]["created"]["restore"].as_object_mut().unwrap();
    restore.remove("backup");
    restore.remove("beforeSha256");
    restore.insert("before".into(), Value::String("{\"theme\":\"dark\"}".into()));
    h.write(STATE, &s.to_string());
    fs::set_permissions(h.p(STATE), fs::Permissions::from_mode(0o444)).unwrap();
    let mut e = Engine::new(h.env()).unwrap();
    let o = e.overview(None);
    fs::set_permissions(h.p(STATE), fs::Permissions::from_mode(0o644)).unwrap();
    let notice = o.startup_notice.expect("failed save told");
    assert!(notice.contains("No se pudo guardar") && notice.contains(STATE), "{notice}");
    assert!(o.can_undo, "migrated registry still usable");
}
