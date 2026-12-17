mod common;
#[path = "snapshot_helpers.rs"]
mod helpers;

use common::*;
use helpers::*;
use skills_control_core::snapshot::{Item, SnapshotDiff};
use std::fs;

fn item(skill: &str, harness: &str) -> Item {
    Item { skill: skill.into(), harness: harness.into() }
}

#[test]
fn diff_reports_every_category_rf19() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude", "gentle-shell"]);
    // `b` is off in Claude Code when the copy is made.
    assert!(e.apply(&ids(&["b"]), false).failures.is_empty());
    let info = e.snapshot_create(None).unwrap();
    assert_eq!(e.snapshot_diff(&info.id).unwrap(), SnapshotDiff::default(), "nothing changed yet");

    assert!(e.apply(&ids(&["a"]), false).failures.is_empty()); // off in both
    assert!(e.apply(&ids(&["b"]), true).failures.is_empty()); // back on
    fs::remove_dir_all(h.p("~/.gentle-shell/agent/skills/c")).unwrap();
    fs::write(h.p("~/src/linked/SKILL.md"), "changed\n").unwrap();
    h.skill("~/.claude/skills", "fresh", "Installed later.");

    let d = e.snapshot_diff(&info.id).unwrap();
    assert_eq!(d.enable, vec![item("a", "Claude Code"), item("a", "Gentle Shell")]);
    assert_eq!(d.disable, vec![item("b", "Claude Code")]);
    assert_eq!(d.missing, vec![item("c", "Gentle Shell")]);
    assert_eq!(d.modified, vec![item("linked", "Claude Code")]);
    assert_eq!(d.new_since, vec![item("fresh", "Claude Code")]);
}

#[test]
fn diff_of_unknown_snapshot_is_an_error() {
    let h = Home::new();
    fixture(h.root());
    let e = h.checked(&["claude"]);
    assert!(e.snapshot_diff("nope").is_err());
}

#[test]
fn restore_mode_and_types_serialise_as_the_ui_expects() {
    use skills_control_core::snapshot::RestoreMode;
    assert_eq!(serde_json::to_string(&RestoreMode::Ticks).unwrap(), "\"ticks\"");
    assert_eq!(serde_json::from_str::<RestoreMode>("\"full\"").unwrap(), RestoreMode::Full);
    let d = serde_json::to_value(SnapshotDiff::default()).unwrap();
    assert!(d.get("newSince").is_some());
}
