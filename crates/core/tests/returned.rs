mod common;
use common::*;
use skills_control_core::engine::Tick;

#[test]
fn reinstalled_skill_is_reported_and_disabled_again_rf15_rf16() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "r", "R.");
    h.write("~/.gentle-shell/agent/settings.json", "{}");
    h.skill("~/.claude/skills", "m", "M.");
    let mut e = h.checked(&["gentle-shell", "claude"]);
    e.apply(&ids(&["r", "m"]), false);
    assert!(e.overview(None).returned.is_empty());
    // A sync rewrites the settings and reinstalls the moved folder.
    h.write("~/.gentle-shell/agent/settings.json", "{}");
    h.skill("~/.claude/skills", "m", "M again.");
    let mut fresh = h.engine();
    let o = fresh.overview(None);
    let mut got: Vec<(String, String)> = o.returned.iter().map(|x| (x.skill.clone(), x.harness.clone())).collect();
    got.sort();
    assert_eq!(got, [("m".into(), "Claude Code".into()), ("r".into(), "Gentle Shell".into())]);
    let r = fresh.disable_returned();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(r.overview.returned.is_empty());
    assert_eq!(row(&r.overview, "r").tick, Tick::Off);
    assert_eq!(row(&r.overview, "m").tick, Tick::Off);
    assert!(h.p("~/.local/share/skills-control/disabled/claude/m.1").exists(), "store never overwritten");
}

#[test]
fn dismissing_makes_them_count_as_active() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "r", "R.");
    h.write("~/.gentle-shell/agent/settings.json", "{}");
    let mut e = h.checked(&["gentle-shell"]);
    e.apply(&ids(&["r"]), false);
    h.write("~/.gentle-shell/agent/settings.json", "{}");
    assert_eq!(e.overview(None).returned.len(), 1);
    e.dismiss_returned().unwrap();
    assert!(h.engine().overview(None).returned.is_empty());
}
