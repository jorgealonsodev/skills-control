mod common;
use common::*;
use skills_control_core::engine::{Tick, NOTICE};
use std::fs;

#[test]
fn move_folder_disable_and_enable_rs01() {
    let h = Home::new();
    let dir = h.skill("~/.claude/skills", "a", "A.");
    let mut e = h.checked(&["claude"]);
    let r = e.apply(&ids(&["a"]), false);
    assert_eq!((r.applied, r.failures.len()), (1, 0));
    assert_eq!(r.notice, NOTICE);
    assert!(!dir.exists());
    let stored = h.p("~/.local/share/skills-control/disabled/claude/a");
    assert!(stored.join("SKILL.md").is_file());
    assert_eq!(row(&r.overview, "a").tick, Tick::Off, "disabled skills stay listed (RF-06)");
    let r = e.apply(&ids(&["a"]), true);
    assert!(r.failures.is_empty());
    assert!(dir.join("SKILL.md").is_file() && !stored.exists());
    assert_eq!(row(&r.overview, "a").tick, Tick::On);
}

#[test]
fn symlinks_move_as_links_and_return_to_same_path_rs02() {
    let h = Home::new();
    let target = h.skill("~/src/real", "lnk", "Linked.");
    fs::create_dir_all(h.p("~/.claude/skills")).unwrap();
    let link = h.p("~/.claude/skills/lnk");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let mut e = h.checked(&["claude"]);
    assert!(e.apply(&ids(&["lnk"]), false).failures.is_empty());
    let stored = h.p("~/.local/share/skills-control/disabled/claude/lnk");
    assert!(fs::symlink_metadata(&stored).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_link(&stored).unwrap(), target);
    assert!(target.join("SKILL.md").is_file(), "link target untouched");
    assert!(e.apply(&ids(&["lnk"]), true).failures.is_empty());
    assert_eq!(fs::read_link(&link).unwrap(), target);
}

#[test]
fn enabling_over_an_existing_skill_is_a_conflict_rs03() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "Original.");
    let mut e = h.checked(&["claude"]);
    e.apply(&ids(&["a"]), false);
    let stored = h.p("~/.local/share/skills-control/disabled/claude/a");
    // A sync reinstalls a different "a"; moving ours back must not overwrite it.
    h.skill("~/.claude/skills", "a", "Reinstalled.");
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.conflicts.len(), 1, "undo asks which one to keep");
    let c = &r.conflicts[0];
    assert_eq!((c.harness_id.as_str(), c.current.as_str()), ("claude", "~/.claude/skills/a"));
    assert_eq!(c.disabled, "~/.local/share/skills-control/disabled/claude/a");
    assert!(h.read("~/.claude/skills/a/SKILL.md").contains("Reinstalled"));
    assert!(h.read("~/.local/share/skills-control/disabled/claude/a/SKILL.md").contains("Original"));
    assert!(r.overview.can_undo, "failed change stays undoable");
    // Through the harness API directly: same conflict.
    let env = h.env();
    let harnesses = skills_control_core::adapters::catalogue(&env);
    let claude = harnesses.iter().find(|x| x.id() == "claude").unwrap();
    let moved = vec![skills_control_core::harness::MovedRecord {
        harness: "claude".into(),
        skill: "a".into(),
        from: h.p("~/.claude/skills/a"),
        to: stored.clone(),
    }];
    let ctx = skills_control_core::harness::Ctx { env: &env, moved: &moved };
    let off = claude.list(&ctx).unwrap().into_iter().find(|s| !s.enabled).unwrap();
    let err = claude.set_enabled(&ctx, &off, true).unwrap_err();
    assert!(matches!(err, skills_control_core::Error::Conflict(_)));
    assert!(stored.exists());
}
