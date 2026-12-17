mod common;
use common::*;
use skills_control_core::engine::Tick;

const PKG: &str = "~/.gentle-shell/versions/5.4.0-1.10.0/node_modules/.pnpm/gentle-pi@5.4.0_x/node_modules/gentle-pi/skills";
const OLD: &str = "~/.gentle-shell/versions/5.3.0-1.10.0/node_modules/.pnpm/gentle-pi@5.3.0_x/node_modules/gentle-pi/skills";

#[test]
fn gentle_builtins_are_locked_with_reason_crit5() {
    let h = Home::new();
    for i in 0..16 {
        h.skill(PKG, &format!("builtin-{i:02}"), "Ships with gentle-pi.");
    }
    h.skill(OLD, "old-only", "Older version.");
    h.skill("~/.gentle-shell/agent/skills", "mine", "Mine.");
    let mut e = h.checked(&["gentle-shell"]);
    let o = e.overview(None);
    let g = o.groups.iter().find(|g| g.kind == "builtin").unwrap();
    assert_eq!(g.label, "De serie");
    assert_eq!(g.total, 16, "newest version only");
    assert_eq!(g.tick, Tick::Locked);
    for r in &g.rows {
        assert_eq!(r.tick, Tick::Locked);
        assert!(r.lock_reason.as_deref().unwrap().contains("de serie"), "{:?}", r.lock_reason);
    }
    assert_eq!(count_rows(&o, "old-only"), 0);
    // Applying to a locked skill changes nothing.
    let r = e.apply(&ids(&["builtin-00"]), false);
    assert_eq!(r.applied, 0);
    assert!(!r.overview.can_undo);
    assert!(!h.p("~/.gentle-shell/agent/settings.json").exists());
}

#[test]
fn codex_system_skills_are_builtin_but_toggleable() {
    // Phase 0 (docs/phase0.md): Codex's own `.system` skills can be disabled.
    let h = Home::new();
    h.skill("~/.codex/skills/.system", "sys", "System.");
    h.skill("~/.codex/skills", "own", "Own.");
    let mut e = h.checked(&["codex"]);
    let o = e.overview(None);
    assert_eq!(row(&o, "sys").tick, Tick::On);
    assert_eq!(row(&o, "sys").lock_reason, None);
    assert_eq!(group_of(&o, "sys").kind, "builtin");
    assert_eq!(row(&o, "own").tick, Tick::On);
}

#[test]
fn plugin_skills_lock_and_group_tick_uses_set_plugin() {
    let h = Home::new();
    let install = h.p("~/.claude/plugins/cache/m/figma/1.0");
    h.skill(&install.join("skills").to_string_lossy(), "figma-a", "Figma A.");
    h.write(
        "~/.claude/plugins/installed_plugins.json",
        &format!("{{\"version\":2,\"plugins\":{{\"figma@m\":[{{\"installPath\":\"{}\"}}]}}}}", install.display()),
    );
    h.write("~/.claude/settings.json", "{\n  \"model\": \"x\",\n  \"enabledPlugins\": {\"figma@m\": true}\n}\n");
    std::fs::create_dir_all(h.p("~/.claude/skills")).unwrap();
    let mut e = h.checked(&["claude"]);
    let o = e.overview(None);
    let g = group_of(&o, "figma-a");
    assert_eq!((g.kind.as_str(), g.label.as_str(), g.plugin.as_deref()), ("plugin", "figma (plugin)", Some("figma@m")));
    assert_eq!(g.tick, Tick::On);
    assert_eq!(row(&o, "figma-a").lock_reason.as_deref(), Some("Los plugins se activan enteros"));
    let r = e.set_plugin("figma@m", false);
    assert!(r.failures.is_empty());
    assert_eq!(group_of(&r.overview, "figma-a").tick, Tick::Off);
    assert!(h.read("~/.claude/settings.json").contains("\"figma@m\": false"));
    assert!(h.read("~/.claude/settings.json").contains("\"model\": \"x\""));
    let r = e.undo();
    assert!(r.failures.is_empty());
    assert_eq!(h.read("~/.claude/settings.json"), "{\n  \"model\": \"x\",\n  \"enabledPlugins\": {\"figma@m\": true}\n}\n");
}
