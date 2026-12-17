//! Gemini: `skills.disabled` in `~/.gemini/settings.json`, by name (docs/phase0.md).
mod common;
use common::*;
use skills_control_core::engine::Tick;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const CFG: &str = "~/.gemini/settings.json";
const ORIG: &str = "{\n  // c\n  \"theme\": \"x\",\n  \"skills\": {\"disabled\": [\"other\"]}\n}\n";

fn disabled(h: &Home) -> Vec<String> {
    let v = skills_control_core::jsonedit::get(&h.read(CFG), &["skills", "disabled"], &h.p(CFG)).unwrap();
    serde_json::from_value(v.unwrap_or_default()).unwrap_or_default()
}

fn setup() -> Home {
    let h = Home::new();
    h.skill("~/.gemini/skills", "gm", "Own.");
    h.skill("~/.agents/skills", "gm", "Same name, shared dir.");
    h.skill("~/.gemini/skills", "keep", "Untouched.");
    h.write(CFG, ORIG);
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o600)).unwrap();
    h
}

#[test]
fn disable_by_name_and_enable_restores_file() {
    let h = setup();
    let mut e = h.checked(&["gemini"]);
    let r = e.apply(&ids(&["gm"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 1);
    assert_eq!(row(&r.overview, "gm").tick, Tick::Off, "both same-name entries hidden");
    assert_eq!(row(&r.overview, "keep").tick, Tick::On);
    assert_eq!(disabled(&h), ["other", "gm"], "added once");
    assert!(h.read(CFG).contains("// c") && h.read(CFG).contains("\"theme\": \"x\""));
    assert!(h.p("~/.agents/skills/gm").is_dir() && h.p("~/.gemini/skills/gm").is_dir());
    assert_eq!(mode(&h, CFG), 0o600);
    let r = e.apply(&ids(&["gm"]), true);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "gm").tick, Tick::On);
    assert_eq!(h.read(CFG), ORIG);
}

#[test]
fn undo_via_engine_restores_config() {
    let h = setup();
    let before = tree(h.root());
    let mut e = h.checked(&["gemini"]);
    assert!(e.apply(&ids(&["gm", "keep"]), false).failures.is_empty());
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before);
}

#[test]
fn existing_disabled_name_is_read() {
    let h = setup();
    h.skill("~/.gemini/skills", "other", "Already disabled.");
    let mut e = h.checked(&["gemini"]);
    assert_eq!(row(&e.overview(None), "other").tick, Tick::Off);
}

#[test]
fn unknown_shape_makes_harness_read_only() {
    let h = Home::new();
    h.skill("~/.gemini/skills", "gm", "Own.");
    h.write(CFG, "{\"skills\": {\"disabled\": \"gm\"}}");
    let mut e = h.checked(&["gemini"]);
    let o = e.overview(None);
    assert!(read_only(&o, "gemini").is_some_and(|m| m.contains("settings.json")), "{:?}", read_only(&o, "gemini"));
    assert_eq!(e.apply(&ids(&["gm"]), false).applied, 0);
    assert_eq!(h.read(CFG), "{\"skills\": {\"disabled\": \"gm\"}}");
}

#[test]
fn read_only_config_is_reported_with_real_tick() {
    let h = setup();
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o444)).unwrap();
    let mut e = h.checked(&["gemini"]);
    let r = e.apply(&ids(&["gm"]), false);
    assert_eq!(r.failures.len(), 1, "same-name entries, one failure (L8): {:?}", r.failures);
    assert!(r.failures.iter().all(|f| f.harness == "Gemini" && f.skill == "gm"), "{:?}", r.failures);
    assert!(r.failures[0].error.contains("settings.json"), "{}", r.failures[0].error);
    assert_eq!(row(&r.overview, "gm").tick, Tick::On);
    assert_eq!(h.read(CFG), ORIG);
}

#[test]
fn trae_reads_agents_and_trae_cn() {
    let h = Home::new();
    h.skill("~/.trae/skills", "t1", "Trae.");
    h.skill("~/.trae-cn/skills", "t2", "Trae CN.");
    h.skill("~/.agents/skills", "t3", "Shared.");
    let mut e = h.checked(&["trae"]);
    let o = e.overview(None);
    for id in ["t1", "t2", "t3"] {
        assert_eq!(row(&o, id).tick, Tick::On, "{id}");
    }
}
