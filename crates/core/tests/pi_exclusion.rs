mod common;
use common::*;
use skills_control_core::engine::Tick;
use std::os::unix::fs::PermissionsExt;

const SETTINGS: &str = "~/.gentle-shell/agent/settings.json";
const ORIGINAL: &str = "{\n  // user comment\n  \"token\": \"secret\",\n  \"skills\": [\"+~/extra\", \"-~/other\"],\n  \"theme\": \"dark\"\n}\n";

#[test]
fn exclusion_add_remove_keeps_foreign_keys_and_comments_crit8() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "g", "G.");
    let f = h.write(SETTINGS, ORIGINAL);
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut e = h.checked(&["gentle-shell"]);
    let r = e.apply(&ids(&["g"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    let text = h.read(SETTINGS);
    assert!(text.contains("\"-~/.gentle-shell/agent/skills/g\""), "{text}");
    for keep in ["// user comment", "\"token\": \"secret\"", "\"+~/extra\"", "\"-~/other\"", "\"theme\": \"dark\""] {
        assert!(text.contains(keep), "lost {keep}");
    }
    assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600, "mode kept (RS-04)");
    assert!(h.p("~/.gentle-shell/agent/skills/g").is_dir(), "folder never moved");
    assert_eq!(row(&r.overview, "g").tick, Tick::Off);
    let backups = h.p("~/.local/share/skills-control/config-backups");
    assert_eq!(std::fs::metadata(&backups).unwrap().permissions().mode() & 0o777, 0o700);
    assert!(std::fs::read_dir(&backups).unwrap().count() >= 1, "backup before write (RS-05)");

    let r = e.apply(&ids(&["g"]), true);
    assert!(r.failures.is_empty());
    assert_eq!(h.read(SETTINGS), ORIGINAL, "remove restores the exact text");
    assert_eq!(row(&r.overview, "g").tick, Tick::On);
}

#[test]
fn shared_agents_folder_uses_exclusion_without_moving() {
    let h = Home::new();
    h.skill("~/.agents/skills", "shared", "S.");
    h.write("~/.pi/agent/settings.json", "{}");
    std::fs::create_dir_all(h.p("~/.pi/agent/skills")).unwrap();
    let mut e = h.checked(&["pi"]);
    let r = e.apply(&ids(&["shared"]), false);
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert!(h.read("~/.pi/agent/settings.json").contains("-~/.agents/skills/shared"));
    assert!(h.p("~/.agents/skills/shared").is_dir());
}

#[test]
fn existing_skill_md_exclusion_is_recognised_and_removed() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "g", "G.");
    h.write(SETTINGS, "{\"skills\": [\"-~/.gentle-shell/agent/skills/g/SKILL.md\"]}");
    let mut e = h.checked(&["gentle-shell"]);
    assert_eq!(row(&e.overview(None), "g").tick, Tick::Off);
    let r = e.apply(&ids(&["g"]), true);
    assert!(r.failures.is_empty());
    assert!(!h.read(SETTINGS).contains("SKILL.md"));
}

#[test]
fn unparsable_settings_makes_harness_read_only() {
    let h = Home::new();
    h.skill("~/.gentle-shell/agent/skills", "g", "G.");
    h.write(SETTINGS, "{\"skills\": 3}");
    let mut e = h.checked(&["gentle-shell"]);
    let o = e.overview(None);
    let gs = o.harnesses.iter().find(|x| x.id == "gentle-shell").unwrap();
    assert!(gs.read_only.as_deref().unwrap_or("").contains("solo lectura"));
    assert_eq!(h.read(SETTINGS), "{\"skills\": 3}");
}
