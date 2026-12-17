mod common;
use common::*;

#[test]
fn groups_follow_origin_order_and_highest_wins() {
    let h = Home::new();
    h.skill("~/.gentle-shell/versions/1.0.0/node_modules/.pnpm/gentle-pi@1.0.0/node_modules/gentle-pi/skills", "shared-builtin", "B.");
    h.skill("~/.claude/skills", "shared-builtin", "Same name, own copy.");
    h.skill("~/.claude/skills", "go-testing", "Gentle.");
    h.skill("~/.claude/skills", "strix", "Repo.");
    h.skill("~/.claude/skills", "mine", "Own.");
    h.write(
        "~/.agents/.skill-lock.json",
        "{\"skills\":{\"Strix Key\":{\"source\":\"usestrix/strix\",\"skillPath\":\"skills/strix/SKILL.md\"}}}",
    );
    h.write("~/.gentle-shell/agent/settings.json", "{}");
    std::fs::create_dir_all(h.p("~/.gentle-shell/agent/skills")).unwrap();
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let o = e.overview(None);
    let kinds: Vec<&str> = o.groups.iter().map(|g| g.kind.as_str()).collect();
    assert_eq!(kinds, ["builtin", "gentle-ai", "repo", "own"]);
    assert_eq!(group_of(&o, "shared-builtin").kind, "builtin");
    assert_eq!(row(&o, "shared-builtin").other_origins, ["Tuyas"]);
    assert_eq!(group_of(&o, "go-testing").kind, "gentle-ai");
    assert_eq!(group_of(&o, "strix").label, "usestrix/strix", "matched by skillPath folder, not key");
    assert_eq!(group_of(&o, "mine").label, "Tuyas");
    // Builtin locked in Gentle, own toggleable in Claude → tick counts Claude only.
    assert_eq!(row(&o, "shared-builtin").tick, skills_control_core::engine::Tick::On);
}

#[test]
fn gentle_ai_name_with_different_content_gets_note() {
    let h = Home::new();
    h.skill("~/.codex/skills", "judgment-day", "Reference.");
    h.skill("~/.claude/skills", "judgment-day", "My own different skill.");
    h.skill("~/.claude/skills", "branch-pr", "Same.");
    h.skill("~/.codex/skills", "branch-pr", "Same.");
    let mut e = h.checked(&["claude"]);
    let o = e.overview(None);
    assert!(row(&o, "judgment-day").note.as_deref().unwrap().contains("gentle-ai"));
    assert_eq!(row(&o, "branch-pr").note, None);
}

#[test]
fn group_tick_and_counts_follow_rows() {
    use skills_control_core::engine::Tick;
    let h = Home::new();
    for id in ["a", "b", "c"] {
        h.skill("~/.claude/skills", id, "Own.");
    }
    let mut e = h.checked(&["claude"]);
    let g = group_of(&e.overview(None), "a").clone();
    assert_eq!((g.tick, g.enabled, g.total), (Tick::On, 3, 3));
    let r = e.apply(&ids(&["a"]), false);
    let g = group_of(&r.overview, "b");
    assert_eq!((g.tick, g.enabled, g.total), (Tick::Mixed, 2, 3));
    // With a filter the group only holds the visible rows (RF-08).
    let g = group_of(&e.overview(Some("b")), "b").clone();
    assert_eq!((g.tick, g.total), (Tick::On, 1));
}
