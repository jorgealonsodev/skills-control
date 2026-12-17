//! Codex: `[[skills.config]] path = "<abs>/SKILL.md"`, `enabled = false` (docs/phase0.md).
mod common;
use common::*;
use skills_control_core::engine::Tick;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const CFG: &str = "~/.codex/config.toml";
const ORIG: &str = "# top comment\nmodel = \"o3\"\n\n[profiles.x]\nmodel = \"y\" # keep\n";

fn setup() -> Home {
    let h = Home::new();
    h.skill("~/.codex/skills", "cx", "Own.");
    h.skill("~/.codex/skills", "keep", "Untouched.");
    h.write(CFG, ORIG);
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o600)).unwrap();
    h
}

fn entry(h: &Home, dir: &str, id: &str) -> String {
    format!("path = \"{}\"", h.p(dir).join(id).join("SKILL.md").display())
}

#[test]
fn disable_adds_entry_and_enable_restores_file() {
    let h = setup();
    let mut e = h.checked(&["codex"]);
    let r = e.apply(&ids(&["cx"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 1);
    assert_eq!(row(&r.overview, "cx").tick, Tick::Off);
    assert_eq!(row(&r.overview, "keep").tick, Tick::On);
    assert!(h.p("~/.codex/skills/cx").is_dir(), "nothing moved");
    let text = h.read(CFG);
    assert!(text.starts_with(ORIG), "foreign content and comments first, untouched: {text}");
    assert!(text.contains("[[skills.config]]") && text.contains(&entry(&h, "~/.codex/skills", "cx")), "{text}");
    assert!(text.contains("enabled = false"), "{text}");
    assert_eq!(mode(&h, CFG), 0o600);
    let r = e.apply(&ids(&["cx"]), true);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "cx").tick, Tick::On);
    assert_eq!(h.read(CFG), ORIG);
}

#[test]
fn undo_via_engine_restores_config() {
    let h = setup();
    let before = tree(h.root());
    let mut e = h.checked(&["codex"]);
    assert!(e.apply(&ids(&["cx", "keep"]), false).failures.is_empty());
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before);
}

#[test]
fn system_builtins_are_toggleable() {
    let h = setup();
    h.skill("~/.codex/skills/.system", "imagegen", "Built in.");
    let mut e = h.checked(&["codex"]);
    let o = e.overview(None);
    assert_eq!(group_of(&o, "imagegen").kind, "builtin");
    assert_eq!(row(&o, "imagegen").tick, Tick::On);
    assert_eq!(row(&o, "imagegen").lock_reason, None);
    let r = e.apply(&ids(&["imagegen"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "imagegen").tick, Tick::Off);
    assert!(h.read(CFG).contains(&entry(&h, "~/.codex/skills/.system", "imagegen")));
}

#[test]
fn existing_entries_are_read_and_kept() {
    let h = Home::new();
    h.skill("~/.agents/skills", "ag", "Shared.");
    h.skill("~/.codex/skills", "cx", "Own.");
    let orig = "[[skills.config]]\npath = \"~/.agents/skills/ag/SKILL.md\" # mine\nenabled = false\n";
    h.write(CFG, orig);
    let mut e = h.checked(&["codex"]);
    let o = e.overview(None);
    assert_eq!(row(&o, "ag").tick, Tick::Off, "~ paths are read");
    assert!(e.apply(&ids(&["cx"]), false).failures.is_empty());
    assert!(h.read(CFG).starts_with(orig), "{}", h.read(CFG));
    assert!(e.apply(&ids(&["cx"]), true).failures.is_empty());
    assert_eq!(h.read(CFG), orig);
}

#[test]
fn unknown_shape_makes_harness_read_only() {
    let h = Home::new();
    h.skill("~/.codex/skills", "cx", "Own.");
    h.write(CFG, "skills = 3\n");
    let mut e = h.checked(&["codex"]);
    let o = e.overview(None);
    assert!(read_only(&o, "codex").is_some_and(|m| m.contains("config.toml")), "{:?}", read_only(&o, "codex"));
    assert_eq!(e.apply(&ids(&["cx"]), false).applied, 0);
    assert_eq!(h.read(CFG), "skills = 3\n");
}

#[test]
fn read_only_config_is_reported_with_real_tick() {
    let h = setup();
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o444)).unwrap();
    let mut e = h.checked(&["codex"]);
    let r = e.apply(&ids(&["cx"]), false);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert!(r.failures[0].error.contains("config.toml"), "{}", r.failures[0].error);
    assert_eq!(row(&r.overview, "cx").tick, Tick::On);
    assert_eq!(h.read(CFG), ORIG);
}
