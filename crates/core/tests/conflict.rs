//! B2 (RS-03): enabling a moved-out skill whose place is taken again (a sync
//! reinstalled it) never overwrites and never does nothing silently: it is
//! reported as a conflict and the user chooses which one to keep.
mod common;
use common::*;
use skills_control_core::engine::{Keep, Tick};

const HOME_A: &str = "~/.claude/skills/a";
const STORED: &str = "~/.local/share/skills-control/disabled/claude/a";
const STORED_1: &str = "~/.local/share/skills-control/disabled/claude/a.1";
const NOTE: &str = "Hay una copia desactivada guardada";

/// `a` disabled by moving, then reinstalled by a sync.
fn reinstalled() -> (Home, skills_control_core::Engine) {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(&["a"]), false).failures.is_empty());
    h.skill("~/.claude/skills", "a", "Reinstalled.");
    (h, e)
}

fn md(h: &Home, rel: &str) -> String {
    h.read(&format!("{rel}/SKILL.md"))
}

#[test]
fn clicking_a_skill_with_a_stored_copy_reports_the_conflict() {
    let (h, mut e) = reinstalled();
    let before = tree(h.root());
    let o = e.overview(None);
    assert_eq!(row(&o, "a").tick, Tick::On);
    assert!(row(&o, "a").note.as_deref().unwrap_or("").contains(NOTE), "{:?}", row(&o, "a").note);
    for on in [true, false] {
        let r = e.apply(&ids(&["a"]), on);
        assert_eq!((r.applied, r.failures.len()), (0, 0), "{:?}", r.failures);
        assert_eq!(r.conflicts.len(), 1, "never a silent no-op");
        let c = &r.conflicts[0];
        assert_eq!((c.skill.as_str(), c.harness.as_str(), c.harness_id.as_str()), ("a", "Claude Code", "claude"));
        assert_eq!((c.current.as_str(), c.disabled.as_str()), (HOME_A, STORED));
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["conflicts"][0]["harnessId"], "claude");
        assert_eq!(tree(h.root()), before, "nothing moved, nothing overwritten");
    }
}

#[test]
fn keep_current_leaves_the_disabled_copy_on_disk_and_is_undoable() {
    let (h, mut e) = reinstalled();
    let r = e.resolve_conflict("a", "claude", Keep::Current);
    assert!(r.failures.is_empty() && r.conflicts.is_empty(), "{:?}", r.failures);
    assert!(md(&h, HOME_A).contains("Reinstalled"));
    assert!(md(&h, STORED).contains("Original"), "never deleted");
    assert!(r.notice.contains(STORED), "{}", r.notice);
    assert_eq!(row(&r.overview, "a").note, None, "no longer a hidden disabled copy");
    assert!(r.overview.returned.is_empty());
    assert!(e.apply(&ids(&["a"]), true).conflicts.is_empty());
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(row(&r.overview, "a").note.as_deref().unwrap_or("").contains(NOTE));
    assert_eq!(e.apply(&ids(&["a"]), true).conflicts.len(), 1);
}

#[test]
fn keep_disabled_swaps_the_copies_and_undo_swaps_back() {
    let (h, mut e) = reinstalled();
    let before = tree(h.root());
    let r = e.resolve_conflict("a", "claude", Keep::Disabled);
    assert!(r.failures.is_empty() && r.conflicts.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 1);
    assert!(md(&h, HOME_A).contains("Original"));
    assert!(md(&h, STORED_1).contains("Reinstalled"), "the installed one is kept, never deleted");
    assert!(!h.p(STORED).exists());
    assert!(r.notice.contains(STORED_1), "{}", r.notice);
    let row_a = row(&r.overview, "a");
    assert_eq!((row_a.tick, row_a.note.clone()), (Tick::On, None));
    assert!(r.overview.can_undo);
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before, "one action, undone as one");
    assert_eq!(e.apply(&ids(&["a"]), true).conflicts.len(), 1);
}

#[test]
fn resolving_without_a_conflict_is_a_failure_and_changes_nothing() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    let before = tree(h.root());
    let r = e.resolve_conflict("a", "claude", Keep::Disabled);
    assert_eq!((r.applied, r.failures.len()), (0, 1));
    assert_eq!(tree(h.root()), before);
}

#[test]
fn enabling_two_stored_copies_reports_the_second_as_conflict() {
    let (h, mut e) = reinstalled();
    // "Desactivar otra vez" stores the reinstalled one too, under a free name.
    assert!(e.disable_returned().failures.is_empty());
    assert!(md(&h, STORED_1).contains("Reinstalled"));
    let r = e.apply(&ids(&["a"]), true);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 0, "not fully applied while a copy is pending");
    assert_eq!(r.conflicts.len(), 1);
    assert_eq!((r.conflicts[0].current.as_str(), r.conflicts[0].disabled.as_str()), (HOME_A, STORED_1));
    assert!(md(&h, HOME_A).contains("Original"));
}
