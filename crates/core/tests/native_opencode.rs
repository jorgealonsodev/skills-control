//! OpenCode: V2 `permissions` deny entry by name (docs/phase0.md).
mod common;
use common::*;
use skills_control_core::engine::Tick;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const CFG: &str = "~/.config/opencode/opencode.json";
const ORIG: &str = "{\n  // mine\n  \"model\": \"x\",\n  \"permissions\": [\n    {\"action\": \"bash\", \"resource\": \"*\", \"effect\": \"allow\"}\n  ]\n}\n";
const DENY: &str = "{\"action\":\"skill\",\"resource\":\"oc\",\"effect\":\"deny\"}";

/// `permissions` entries as compact JSON (comments stripped by the parser).
fn rules(h: &Home, rel: &str) -> Vec<String> {
    let f = h.p(rel);
    let v = skills_control_core::jsonedit::get(&h.read(rel), &["permissions"], &f).unwrap();
    v.and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().map(|r| r.to_string()).collect()
}

fn setup() -> Home {
    let h = Home::new();
    h.skill("~/.config/opencode/skills", "oc", "Own.");
    h.skill("~/.claude/skills", "oc", "Same name in a shared dir.");
    h.skill("~/.config/opencode/skills", "keep", "Untouched.");
    h.write(CFG, ORIG);
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o640)).unwrap();
    h
}

#[test]
fn disable_writes_v2_deny_and_enable_restores_file() {
    let h = setup();
    let mut e = h.checked(&["opencode"]);
    let r = e.apply(&ids(&["oc"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, 1);
    assert_eq!(row(&r.overview, "oc").tick, Tick::Off, "every same-name entry hidden");
    assert_eq!(row(&r.overview, "keep").tick, Tick::On);
    assert!(h.p("~/.config/opencode/skills/oc").is_dir() && h.p("~/.claude/skills/oc").is_dir(), "nothing moved");
    let text = h.read(CFG);
    assert!(text.contains("// mine") && text.contains("\"model\": \"x\""), "{text}");
    assert_eq!(rules(&h, CFG).len(), 2);
    assert_eq!(rules(&h, CFG)[1], DENY);
    assert_eq!(mode(&h, CFG), 0o640);
    let r = e.apply(&ids(&["oc"]), true);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "oc").tick, Tick::On);
    assert_eq!(h.read(CFG), ORIG);
}

#[test]
fn undo_via_engine_restores_config() {
    let h = setup();
    let before = tree(h.root());
    let mut e = h.checked(&["opencode"]);
    assert!(e.apply(&ids(&["oc"]), false).failures.is_empty());
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before);
    assert_eq!(row(&r.overview, "oc").tick, Tick::On);
}

#[test]
fn v1_permission_deny_is_read_as_disabled_and_enable_removes_it() {
    let h = Home::new();
    h.skill("~/.config/opencode/skills", "oc", "Own.");
    let v1 = "{\n  // c\n  \"permission\": {\"skill\": {\"*\": \"allow\", \"oc\": \"deny\"}}\n}\n";
    h.write(CFG, v1);
    let mut e = h.checked(&["opencode"]);
    assert_eq!(row(&e.overview(None), "oc").tick, Tick::Off);
    let r = e.apply(&ids(&["oc"]), true);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "oc").tick, Tick::On);
    let text = h.read(CFG);
    assert!(text.contains("\"*\": \"allow\"") && text.contains("// c") && !text.contains("\"oc\""), "{text}");
    // Disabling again writes the V2 form.
    let r = e.apply(&ids(&["oc"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(rules(&h, CFG), [DENY]);
}

#[test]
fn jsonc_file_is_used_when_it_is_the_one_present() {
    let h = Home::new();
    h.skill("~/.config/opencode/skills", "oc", "Own.");
    h.write("~/.config/opencode/opencode.jsonc", "{\n  // jsonc\n}\n");
    let mut e = h.checked(&["opencode"]);
    assert!(e.apply(&ids(&["oc"]), false).failures.is_empty());
    assert!(!h.p(CFG).exists());
    assert_eq!(rules(&h, "~/.config/opencode/opencode.jsonc"), [DENY]);
    assert!(h.read("~/.config/opencode/opencode.jsonc").contains("// jsonc"));
}

#[test]
fn unknown_shape_makes_harness_read_only() {
    let h = Home::new();
    h.skill("~/.config/opencode/skills", "oc", "Own.");
    h.write(CFG, "{\"permissions\": 3}");
    let mut e = h.checked(&["opencode"]);
    let o = e.overview(None);
    assert!(read_only(&o, "opencode").is_some_and(|m| m.contains("opencode.json")), "{:?}", read_only(&o, "opencode"));
    let r = e.apply(&ids(&["oc"]), false);
    assert_eq!(r.applied, 0);
    assert_eq!(h.read(CFG), "{\"permissions\": 3}");
}

#[test]
fn read_only_config_is_reported_with_real_tick() {
    let h = setup();
    fs::set_permissions(h.p(CFG), fs::Permissions::from_mode(0o444)).unwrap();
    let mut e = h.checked(&["opencode"]);
    let r = e.apply(&ids(&["oc"]), false);
    // Two same-name entries fail on the same file: reported once (L8).
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert!(r.failures[0].harness == "OpenCode" && r.failures[0].skill == "oc", "{:?}", r.failures);
    assert!(r.failures[0].error.contains("opencode.json"), "{}", r.failures[0].error);
    assert_eq!(row(&r.overview, "oc").tick, Tick::On, "real state");
    assert_eq!(h.read(CFG), ORIG);
}

#[test]
fn reads_singular_skill_dir() {
    let h = Home::new();
    h.skill("~/.config/opencode/skill", "sing", "Singular dir.");
    let mut e = h.checked(&["opencode"]);
    assert_eq!(row(&e.overview(None), "sing").tick, Tick::On);
}
