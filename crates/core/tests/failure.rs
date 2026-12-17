mod common;
use common::*;
use skills_control_core::engine::Tick;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn setup() -> Home {
    let h = Home::new();
    h.skill("~/.claude/skills", "x", "X.");
    h.skill("~/.gentle-shell/agent/skills", "x", "X.");
    h.write("~/.gentle-shell/agent/settings.json", "{\"skills\": []}\n");
    h
}

fn check(h: &Home) {
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let r = e.apply(&ids(&["x"]), false);
    assert_eq!(r.failures.len(), 1, "{:?}", r.failures);
    assert_eq!(r.failures[0].harness, "Gentle Shell");
    assert_eq!(r.failures[0].skill, "x");
    assert!(r.failures[0].error.contains("settings.json"), "says where: {}", r.failures[0].error);
    assert_eq!(r.applied, 1, "Claude change kept (RF-10)");
    assert!(!h.p("~/.claude/skills/x").exists());
    let row = row(&r.overview, "x");
    assert_eq!(row.tick, Tick::Mixed, "real state");
    assert_eq!(row.active_in, ["Gentle Shell"]);
    assert_eq!(h.read("~/.gentle-shell/agent/settings.json"), "{\"skills\": []}\n");
}

#[test]
fn read_only_config_file_is_reported_crit6() {
    let h = setup();
    let f = h.p("~/.gentle-shell/agent/settings.json");
    fs::set_permissions(&f, fs::Permissions::from_mode(0o444)).unwrap();
    check(&h);
    fs::set_permissions(&f, fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn read_only_config_dir_is_reported_crit6() {
    let h = setup();
    let d = h.p("~/.gentle-shell/agent");
    fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    check(&h);
    fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
}
