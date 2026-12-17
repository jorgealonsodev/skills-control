//! T11 (review-ace2e5430f7e9e76): failures that need a second file system or
//! a failing rollback, simulated with `fsutil::fault` on a fake home.
#[path = "../tests/common/mod.rs"]
mod common;
use crate::engine::{Keep, Tick};
use crate::fsutil::fault::{on_move, Fault};
use common::*;
use serde_json::Value;

const HOME_A: &str = "~/.claude/skills/a";
const STORED: &str = "~/.local/share/skills-control/disabled/claude/a";
const STORED_1: &str = "~/.local/share/skills-control/disabled/claude/a.1";
const STATE: &str = "~/.local/state/skills-control/state.json";

fn moved_to(h: &Home) -> Vec<String> {
    let s: Value = serde_json::from_str(&h.read(STATE)).unwrap();
    s["moved"].as_array().unwrap().iter().map(|m| m["to"].as_str().unwrap().to_string()).collect()
}

fn has(h: &Home, rel: &str) -> bool {
    h.p(&format!("{rel}/SKILL.md")).is_file()
}

/// R3-skip-prone-coverage: always runs, no second file system needed.
#[test]
fn partial_move_on_apply_keeps_the_full_copy_recorded() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    on_move(&h.p(HOME_A), Fault::PartialRemove);
    let r = e.apply(&ids(&["a"]), false);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    let err = &r.failures[0].error;
    assert!(err.contains("incompleto") && err.contains(&h.p(STORED).display().to_string()), "{err}");
    assert!(has(&h, STORED), "full copy kept");
    assert!(moved_to(&h).contains(&h.p(STORED).display().to_string()), "full copy recorded");
    assert_eq!(count_rows(&r.overview, "a"), 1, "still listed");
}

/// R3-undo-partial-not-recorded: the undo's move back leaves the full copy
/// in the harness folder; the record no longer points at the store.
#[test]
fn partial_move_on_undo_points_at_the_full_copy() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(&["a"]), false).failures.is_empty());
    on_move(&h.p(STORED), Fault::PartialRemove);
    let r = e.undo();
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert!(r.failures[0].error.contains("incompleto"), "{:?}", r.failures);
    assert!(has(&h, HOME_A), "full copy back in place");
    assert!(!moved_to(&h).contains(&h.p(STORED).display().to_string()), "record dropped");
    assert_eq!(count_rows(&r.overview, "a"), 1);
    assert_eq!(row(&r.overview, "a").tick, Tick::On, "the app sees the full copy");
    assert!(!r.overview.can_undo, "the move is done: nothing left to undo");
}

/// R3-rollback-failure-untested: the conflict choice fails at its last step
/// and the rollback move fails too.
#[test]
fn failed_rollback_keeps_the_copy_recorded_and_names_every_place() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(&["a"]), false).failures.is_empty());
    h.skill("~/.claude/skills", "a", "Reinstalled.");
    on_move(&h.p(STORED), Fault::Fail);
    on_move(&h.p(STORED_1), Fault::Fail);
    let r = e.resolve_conflict("a", "claude", Keep::Disabled);
    assert_eq!((r.applied, r.failures.len()), (0, 1), "{:?}", r.failures);
    let err = &r.failures[0].error;
    assert!(err.contains("no se ha podido deshacer"), "{err}");
    assert!(err.contains(STORED) && err.contains(STORED_1), "{err}");
    assert!(has(&h, STORED) && has(&h, STORED_1), "no copy lost");
    let moved = moved_to(&h);
    assert!(moved.contains(&h.p(STORED_1).display().to_string()), "stranded copy recorded: {moved:?}");
    assert!(moved.contains(&h.p(STORED).display().to_string()), "{moved:?}");
    assert_eq!(count_rows(&r.overview, "a"), 1, "still listed");
}
