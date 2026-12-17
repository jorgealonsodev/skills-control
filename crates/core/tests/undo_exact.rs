//! Criterion 2 (S12) / RF-11: disabling a group and undoing leaves folders,
//! links and configuration files byte-identical, for every mechanism.
mod common;
use common::*;

/// Disables `skills` in `harness`, undoes, and checks every file is as before.
fn roundtrip(h: &Home, harness: &str, skills: &[&str]) {
    let before = tree(h.root());
    let mut e = h.checked(&[harness]);
    let r = e.apply(&ids(skills), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(r.applied, skills.len());
    assert_ne!(tree(h.root()), before, "disable changed something");
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before, "bytes identical, no extra files");
    assert!(!r.overview.can_undo);
}

fn skills(h: &Home, dir: &str) {
    for id in ["s1", "s2"] {
        h.skill(dir, id, "Mine.");
    }
}

const PI: &str = "~/.pi/agent/settings.json";

#[test]
fn pi_settings_missing() {
    let h = Home::new();
    skills(&h, "~/.pi/agent/skills");
    roundtrip(&h, "pi", &["s1", "s2"]);
}

#[test]
fn pi_settings_without_skills_key() {
    for text in ["{\n  // c\n  \"theme\": \"dark\"\n}\n", "{\"theme\":\"dark\"}", "{}\n"] {
        let h = Home::new();
        skills(&h, "~/.pi/agent/skills");
        h.write(PI, text);
        roundtrip(&h, "pi", &["s1", "s2"]);
    }
}

#[test]
fn pi_user_empty_skills_array_stays() {
    for text in ["{\"skills\": []}\n", "{\n  \"skills\": [\n    \"-~/x\"\n  ]\n}\n"] {
        let h = Home::new();
        skills(&h, "~/.pi/agent/skills");
        h.write(PI, text);
        roundtrip(&h, "pi", &["s1", "s2"]);
    }
}

const OC: &str = "~/.config/opencode/opencode.json";

#[test]
fn opencode_config_missing() {
    let h = Home::new();
    skills(&h, "~/.config/opencode/skills");
    roundtrip(&h, "opencode", &["s1", "s2"]);
}

#[test]
fn opencode_config_without_permissions() {
    for text in ["{\n  \"$schema\": \"x\",\n  // c\n  \"model\": \"m\"\n}\n", "{\"model\":\"m\"}", "{}"] {
        let h = Home::new();
        skills(&h, "~/.config/opencode/skills");
        h.skill("~/.claude/skills", "s1", "Same name.");
        h.write(OC, text);
        roundtrip(&h, "opencode", &["s1", "s2"]);
    }
}

#[test]
fn opencode_user_permissions_array_stays() {
    let h = Home::new();
    skills(&h, "~/.config/opencode/skills");
    h.write(OC, "{\n  \"permissions\": []\n}\n");
    roundtrip(&h, "opencode", &["s1", "s2"]);
}

const GEM: &str = "~/.gemini/settings.json";

#[test]
fn gemini_settings_missing() {
    let h = Home::new();
    skills(&h, "~/.gemini/skills");
    roundtrip(&h, "gemini", &["s1", "s2"]);
}

#[test]
fn gemini_settings_without_disabled() {
    for text in [
        "{\n  \"theme\": \"x\"\n}\n",
        "{\n  \"skills\": {\n    \"enabled\": true\n  }\n}\n",
        "{\n  \"skills\": {}\n}\n",
        "{\n  \"skills\": {\n    \"disabled\": []\n  }\n}\n",
    ] {
        let h = Home::new();
        skills(&h, "~/.gemini/skills");
        h.write(GEM, text);
        roundtrip(&h, "gemini", &["s1", "s2"]);
    }
}

const CX: &str = "~/.codex/config.toml";

#[test]
fn codex_config_missing() {
    let h = Home::new();
    skills(&h, "~/.codex/skills");
    roundtrip(&h, "codex", &["s1", "s2"]);
}

#[test]
fn codex_config_variants() {
    for text in [
        "model = \"o3\"\n",
        "model = \"o3\"",
        "# only a comment\n",
        "[skills]\nfoo = 1\n",
        "skills.config = []\n",
        "[skills]\nconfig = []\n",
    ] {
        let h = Home::new();
        skills(&h, "~/.codex/skills");
        h.write(CX, text);
        roundtrip(&h, "codex", &["s1", "s2"]);
    }
}

#[test]
fn move_folder_with_symlink() {
    let h = Home::new();
    skills(&h, "~/.claude/skills");
    let target = h.skill("~/src/linked", "s3", "Linked.");
    std::os::unix::fs::symlink(&target, h.p("~/.claude/skills/s3")).unwrap();
    roundtrip(&h, "claude", &["s1", "s2", "s3"]);
}

#[test]
fn user_edit_after_disable_is_kept_by_undo() {
    let h = Home::new();
    skills(&h, "~/.config/opencode/skills");
    h.write(OC, "{\"model\":\"m\"}");
    let mut e = h.checked(&["opencode"]);
    assert!(e.apply(&ids(&["s1"]), false).failures.is_empty());
    // The user (or OpenCode) edits the file before Deshacer.
    let edited = h.read(OC).replace("\"model\":\"m\"", "\"model\":\"m\",\n  \"theme\": \"t\"");
    h.write(OC, &edited);
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    let v: serde_json::Value = serde_json::from_str(&h.read(OC)).unwrap();
    assert_eq!(v, serde_json::json!({"model": "m", "theme": "t"}), "only our rule and its container removed");
}

#[test]
fn created_config_file_with_user_content_is_kept() {
    let h = Home::new();
    skills(&h, "~/.gemini/skills");
    let mut e = h.checked(&["gemini"]);
    assert!(e.apply(&ids(&["s1"]), false).failures.is_empty());
    let edited = h.read(GEM).replacen('{', "{\n  \"theme\": \"t\",", 1);
    h.write(GEM, &edited);
    assert!(e.undo().failures.is_empty());
    let v: serde_json::Value = serde_json::from_str(&h.read(GEM)).unwrap();
    assert_eq!(v, serde_json::json!({"theme": "t"}));
}

#[test]
fn state_saved_without_created_still_undoes() {
    // A last action written before `created` existed (old state.json).
    let h = Home::new();
    skills(&h, "~/.pi/agent/skills");
    let entry = "-~/.pi/agent/skills/s1";
    h.write(PI, &format!("{{\n  \"skills\": [\n    \"{entry}\"\n  ]\n}}\n"));
    let file = h.p(PI).display().to_string();
    let state = serde_json::json!({
        "version": 1,
        "checked": ["pi"],
        "lastAction": {"label": "Desactivar «s1»", "changes": [{
            "kind": "jsonArrayEntry", "harness": "pi", "file": file,
            "path": ["skills"], "entry": entry, "added": true
        }]}
    });
    h.write("~/.local/state/skills-control/state.json", &state.to_string());
    let mut e = h.engine();
    assert!(e.overview(None).can_undo);
    assert!(e.undo().failures.is_empty());
    assert_eq!(h.read(PI), "{\n  \"skills\": []\n}\n", "old changes keep the container");
}
