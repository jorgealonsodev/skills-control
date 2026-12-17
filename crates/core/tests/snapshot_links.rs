//! A3: a full restore of a linked skill restores only the link itself; the
//! folder the link points to is never rewritten.
mod common;
#[path = "snapshot_helpers.rs"]
mod helpers;

use common::*;
use helpers::*;
use skills_control_core::snapshot::RestoreMode;
use std::fs;

#[test]
fn full_restore_never_rewrites_an_existing_link_target() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let info = e.snapshot_create(None).unwrap();
    // The user edits the linked source (e.g. a git checkout of their skill).
    fs::write(h.p("~/src/linked/SKILL.md"), "mine\n").unwrap();
    let r = e.snapshot_restore(&info.id, RestoreMode::Full, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(h.read("~/src/linked/SKILL.md"), "mine\n", "link target untouched");
    assert_eq!(fs::read_link(h.p("~/.claude/skills/linked")).unwrap(), h.p("~/src/linked"));
    assert!(!h.p("~/.local/share/skills-control/replaced").exists(), "nothing replaced");
}

#[test]
fn full_restore_puts_back_a_retargeted_link_only() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let info = e.snapshot_create(None).unwrap();
    h.write("~/src/other/SKILL.md", "other\n");
    let link = h.p("~/.claude/skills/linked");
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(h.p("~/src/other"), &link).unwrap();
    fs::write(h.p("~/src/linked/SKILL.md"), "mine\n").unwrap();
    let r = e.snapshot_restore(&info.id, RestoreMode::Full, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(fs::read_link(&link).unwrap(), h.p("~/src/linked"), "the link is restored");
    assert_eq!(h.read("~/src/linked/SKILL.md"), "mine\n", "its target is not rewritten");
    assert_eq!(h.read("~/src/other/SKILL.md"), "other\n");
    // The replaced link is kept, as a link.
    let kept: Vec<_> = fs::read_dir(h.p("~/.local/share/skills-control/replaced")).unwrap().flatten().collect();
    let claude = kept[0].path().join("claude");
    let entries: Vec<_> = fs::read_dir(&claude).unwrap().flatten().collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(fs::read_link(entries[0].path()).unwrap(), h.p("~/src/other"));
}
