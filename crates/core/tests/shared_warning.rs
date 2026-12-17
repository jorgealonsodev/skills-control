mod common;
use common::*;
use skills_control_core::engine::Tick;

#[test]
fn moving_from_claude_warns_about_opencode_crit7_rf13() {
    let h = Home::new();
    h.skill("~/.claude/skills", "s", "Shared.");
    h.skill("~/.claude/skills", "t", "Shared too.");
    std::fs::create_dir_all(h.p("~/.config/opencode/skills")).unwrap();
    let mut e = h.checked(&["claude"]);
    let p = e.plan(&ids(&["s"]), false);
    assert_eq!(
        p.warnings,
        ["Desactivar «s» en Claude Code también la quitará de OpenCode, que lee la misma carpeta (~/.claude/skills)."]
    );
    let p = e.plan(&ids(&["s", "t"]), false);
    assert_eq!(p.warnings.len(), 1);
    assert!(p.warnings[0].starts_with("Desactivar 2 skills en Claude Code también las quitará de OpenCode"));
    assert!(e.plan(&ids(&["s"]), true).warnings.is_empty());
    // Both checked: intentional, no warning.
    e.set_checked(&ids(&["claude", "opencode"])).unwrap();
    assert!(e.plan(&ids(&["s"]), false).warnings.is_empty());
}

#[test]
fn pi_exclusion_does_not_warn() {
    let h = Home::new();
    h.skill("~/.agents/skills", "a", "A.");
    h.write("~/.pi/agent/settings.json", "{}");
    std::fs::create_dir_all(h.p("~/.pi/agent/skills")).unwrap();
    std::fs::create_dir_all(h.p("~/.gemini/skills")).unwrap();
    let e = h.checked(&["pi"]);
    assert!(e.plan(&ids(&["a"]), false).warnings.is_empty());
}

#[test]
fn state_comes_from_all_read_dirs() {
    let h = Home::new();
    h.skill("~/.claude/skills", "s", "Shared.");
    std::fs::create_dir_all(h.p("~/.config/opencode/skills")).unwrap();
    let mut e = h.checked(&["claude", "opencode"]);
    let r = e.apply(&ids(&["s"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "s").tick, Tick::Off, "moved once, off in both");
    // Only OpenCode checked: still listed as disabled via the moved record.
    let o = e.set_checked(&ids(&["opencode"])).unwrap();
    assert_eq!(row(&o, "s").tick, Tick::Off);
    let r = e.apply(&ids(&["s"]), true);
    assert!(r.failures.is_empty());
    assert!(h.p("~/.claude/skills/s").is_dir());
}
