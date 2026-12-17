mod common;
use common::*;
use skills_control_core::engine::Tick;

fn setup() -> Home {
    let h = Home::new();
    for id in ["g1", "g2", "g3"] {
        h.skill("~/.claude/skills", id, "Mine.");
    }
    let target = h.skill("~/src/linked", "g4", "Linked.");
    std::os::unix::fs::symlink(&target, h.p("~/.claude/skills/g4")).unwrap();
    for id in ["g1", "g2"] {
        h.skill("~/.gentle-shell/agent/skills", id, "Mine.");
    }
    h.write("~/.gentle-shell/agent/settings.json", "{\n  // c\n  \"skills\": [\"-~/x\"],\n  \"k\": 1\n}\n");
    h
}

#[test]
fn group_disable_then_undo_restores_everything_crit2_rf11() {
    let h = setup();
    let before = tree(h.root());
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let all = ids(&["g1", "g2", "g3", "g4"]);
    let r = e.apply(&all, false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 6);
    assert!(r.overview.can_undo);
    assert_eq!(r.overview.undo_label.as_deref(), Some("Desactivar 4 skills"));
    assert_ne!(tree(h.root()), before);
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before, "folders, links and configs exactly as before");
    assert!(!r.overview.can_undo);
    for id in &all {
        assert_eq!(row(&r.overview, id).tick, Tick::On);
    }
}

#[test]
fn undo_survives_restart() {
    let h = setup();
    let before = tree(h.root());
    h.checked(&["claude", "gentle-shell"]).apply(&ids(&["g1"]), false);
    let mut fresh = h.engine();
    assert!(fresh.overview(None).can_undo);
    assert!(fresh.undo().failures.is_empty());
    assert_eq!(tree(h.root()), before);
}

#[test]
fn disable_in_two_harnesses_and_enable_back_crit1() {
    let h = setup();
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let r = e.apply(&ids(&["g1"]), false);
    assert_eq!(r.applied, 2);
    assert!(!h.p("~/.claude/skills/g1").exists());
    assert!(h.read("~/.gentle-shell/agent/settings.json").contains("-~/.gentle-shell/agent/skills/g1"));
    let r = e.apply(&ids(&["g1"]), true);
    assert_eq!(r.applied, 2);
    assert!(h.p("~/.claude/skills/g1").is_dir());
    assert!(!h.read("~/.gentle-shell/agent/settings.json").contains("/g1"));
}

#[test]
fn mixed_tick_shows_where_active_crit3() {
    let h = setup();
    let mut e = h.checked(&["claude"]);
    e.apply(&ids(&["g1"]), false);
    let o = e.set_checked(&ids(&["claude", "gentle-shell"])).unwrap();
    let r = row(&o, "g1");
    assert_eq!(r.tick, Tick::Mixed);
    assert_eq!(r.active_in, ["Gentle Shell"]);
    assert!(row(&o, "g2").active_in.is_empty());
    // Mixed → tick enables everywhere.
    let r = e.apply(&ids(&["g1"]), true);
    assert_eq!(r.applied, 1, "only the harness where it was off");
    assert_eq!(row(&r.overview, "g1").tick, Tick::On);
}
