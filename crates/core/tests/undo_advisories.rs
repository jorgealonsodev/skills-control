//! Review advisories of 430767b: legacy `before` migration, restore of a
//! file the add created, notice when exact restore is lost (R4), and
//! toggles of failed reverts kept (A4).
mod common;
use common::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::PermissionsExt;

const PI: &str = "~/.pi/agent/settings.json";
const STATE: &str = "~/.local/state/skills-control/state.json";
const ONE_LINE: &str = "{\"theme\":\"dark\"}";

fn sha(t: &str) -> String {
    hex::encode(Sha256::digest(t.as_bytes()))
}

fn pi_home() -> Home {
    let h = Home::new();
    h.skill("~/.pi/agent/skills", "s1", "Mine.");
    h
}

fn state(h: &Home) -> Value {
    serde_json::from_str(&h.read(STATE)).unwrap()
}

#[test]
fn legacy_before_text_moves_to_a_private_backup_and_survives_resaves() {
    let h = pi_home();
    h.write(PI, ONE_LINE);
    h.checked(&["pi"]).apply(&ids(&["s1"]), false);
    // Turn the saved action into what an older version wrote.
    let mut s = state(&h);
    let restore = &mut s["lastAction"]["changes"][0]["created"]["restore"];
    let old_backup = restore["backup"].as_str().unwrap().to_string();
    fs::remove_file(&old_backup).unwrap();
    let r = restore.as_object_mut().unwrap();
    r.remove("backup");
    r.remove("beforeSha256");
    r.insert("before".into(), Value::String(ONE_LINE.into()));
    h.write(STATE, &s.to_string());

    // Load and resave (any action saves state.json).
    h.checked(&["pi"]);
    let text = h.read(STATE);
    assert!(!text.contains("dark"), "config contents never go back into state.json");
    let s = state(&h);
    let restore = &s["lastAction"]["changes"][0]["created"]["restore"];
    assert_eq!(restore["beforeSha256"], sha(ONE_LINE));
    let backup = restore["backup"].as_str().expect("backup recorded");
    assert_eq!(fs::read_to_string(backup).unwrap(), ONE_LINE);
    assert_eq!(fs::metadata(backup).unwrap().permissions().mode() & 0o777, 0o600);

    let r = h.engine().undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(h.read(PI), ONE_LINE, "exact bytes after a resave and a restart");
}

#[test]
fn undo_of_an_add_that_created_the_file_removes_it_without_a_backup() {
    let h = pi_home();
    let written = "{\"skills\": [\"-~/.pi/agent/skills/s1\"], \"z\": 0}\n";
    h.write(PI, written);
    let st = serde_json::json!({
        "version": 1, "checked": ["pi"],
        "lastAction": {"label": "Desactivar «s1»", "changes": [{
            "kind": "jsonArrayEntry", "harness": "pi", "file": h.p(PI), "path": ["skills"],
            "entry": "-~/.pi/agent/skills/s1", "added": true,
            "created": {"file": true, "restore": {"beforeSha256": sha(""), "afterSha256": sha(written)}}
        }]}
    });
    h.write(STATE, &st.to_string());
    let r = h.engine().undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(!h.p(PI).exists(), "there was no file before the add");
}

#[test]
fn undo_says_when_the_exact_bytes_cannot_come_back() {
    let h = pi_home();
    h.write(PI, ONE_LINE);
    let mut e = h.checked(&["pi"]);
    assert!(e.apply(&ids(&["s1"]), false).failures.is_empty());
    for b in fs::read_dir(h.p("~/.local/share/skills-control/config-backups")).unwrap().flatten() {
        fs::remove_file(b.path()).unwrap();
    }
    let r = e.undo();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(r.notice.contains("~/.pi/agent/settings.json no ha quedado byte a byte"), "{}", r.notice);
    assert!(!h.read(PI).contains("s1"), "our entry is removed anyway");
}

#[test]
fn undo_keeps_the_toggle_of_a_change_it_could_not_revert() {
    let h = Home::new();
    h.skill("~/.claude/skills", "s1", "Mine.");
    h.skill("~/.gentle-shell/agent/skills", "s1", "Mine.");
    let mut e = h.checked(&["claude", "gentle-shell"]);
    assert_eq!(e.apply(&ids(&["s1"]), false).applied, 2);
    h.skill("~/.claude/skills", "s1", "Reinstalled.");
    let r = e.undo();
    assert_eq!(r.conflicts.len(), 1);
    assert!(r.overview.can_undo);
    let returned: Vec<_> = r.overview.returned.iter().map(|x| (x.skill.as_str(), x.harness.as_str())).collect();
    assert_eq!(returned, [("s1", "Claude Code")], "still counted as disabled by the user in Claude Code only");
}
