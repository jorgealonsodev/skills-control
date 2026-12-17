mod common;
#[path = "snapshot_helpers.rs"]
mod helpers;

use common::*;
use helpers::*;
use skills_control_core::engine::{Overview, Tick};
use skills_control_core::snapshot::RestoreMode;
use skills_control_core::Engine;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const ALL: [&str; 5] = ["a", "b", "linked", "c", "shared"];

fn ticks(o: &Overview) -> BTreeMap<String, Tick> {
    o.groups.iter().flat_map(|g| &g.rows).map(|r| (r.id.clone(), r.tick)).collect()
}

fn setup() -> (Home, Engine) {
    let h = Home::new();
    fixture(h.root());
    let e = h.checked(&["claude", "gentle-shell"]);
    (h, e)
}

fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if fs::symlink_metadata(&p).unwrap().is_dir() {
            out.extend(files_under(&p));
        } else if let Ok(t) = fs::read_to_string(&p) {
            out.push(t);
        }
    }
    out
}

#[test]
fn ticks_restore_brings_back_the_same_active_skills_and_undoes_as_one_crit9() {
    let (h, mut e) = setup();
    let before_ticks = ticks(&e.overview(None));
    let before = tree(h.root());
    let info = e.snapshot_create(None).unwrap();
    let off = e.apply(&ids(&ALL), false);
    assert!(off.failures.is_empty());
    let disabled = ticks(&off.overview);
    let r = e.snapshot_restore(&info.id, RestoreMode::Ticks, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(ticks(&r.overview), before_ticks);
    assert_eq!(tree(h.root()), before);
    assert!(r.overview.can_undo);
    let u = e.undo();
    assert!(u.failures.is_empty(), "{:?}", u.failures);
    assert_eq!(u.applied, 6, "every change of the restore undone at once");
    assert_eq!(ticks(&u.overview), disabled, "undo reverts the whole restore");
    for id in ALL {
        assert_eq!(disabled[id], Tick::Off, "{id}");
    }
}

#[test]
fn ticks_restore_never_touches_content_rf20() {
    let (h, mut e) = setup();
    let info = e.snapshot_create(None).unwrap();
    fs::write(h.p("~/.claude/skills/a/SKILL.md"), "mine\n").unwrap();
    fs::remove_dir_all(h.p("~/.gentle-shell/agent/skills/c")).unwrap();
    let r = e.snapshot_restore(&info.id, RestoreMode::Ticks, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(h.read("~/.claude/skills/a/SKILL.md"), "mine\n");
    assert!(!h.p("~/.gentle-shell/agent/skills/c").exists());
}

#[test]
fn full_restore_recovers_deleted_skills_identical_links_as_links_crit10_rs09() {
    let (h, mut e) = setup();
    let run = h.p("~/.claude/skills/b/scripts/run.sh");
    fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
    let before = tree(h.root());
    let info = e.snapshot_create(None).unwrap();
    fs::remove_dir_all(h.p("~/.claude/skills/b")).unwrap();
    fs::remove_file(h.p("~/.claude/skills/linked")).unwrap();
    fs::remove_dir_all(h.p("~/src/linked")).unwrap(); // the link target is gone too
    let r = e.snapshot_restore(&info.id, RestoreMode::Full, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(tree(h.root()), before, "byte-identical, link restored as a link");
    assert_eq!(fs::metadata(&run).unwrap().permissions().mode() & 0o777, 0o755);
}

#[test]
fn full_restore_replaces_modified_keeping_the_current_version_rs01() {
    let (h, mut e) = setup();
    let info = e.snapshot_create(None).unwrap();
    fs::write(h.p("~/.claude/skills/a/SKILL.md"), "mine\n").unwrap();
    let r = e.snapshot_restore(&info.id, RestoreMode::Full, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(h.read("~/.claude/skills/a/SKILL.md"), skill_md("a"));
    let kept = files_under(&h.p("~/.local/share/skills-control/replaced"));
    assert_eq!(kept, vec!["mine\n".to_string()], "replaced version preserved, never deleted");
}

#[test]
fn full_restore_recovers_a_disabled_skill_still_disabled_rf18() {
    let (h, mut e) = setup();
    assert!(e.apply(&ids(&["b"]), false).failures.is_empty());
    let info = e.snapshot_create(None).unwrap();
    fs::remove_dir_all(h.p("~/.local/share/skills-control/disabled/claude/b")).unwrap();
    let r = e.snapshot_restore(&info.id, RestoreMode::Full, &[]).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    assert_eq!(row(&r.overview, "b").tick, Tick::Off);
    assert!(!h.p("~/.claude/skills/b").exists());
    let stored = files_under(&h.p("~/.local/share/skills-control/disabled/claude"));
    assert!(stored.contains(&skill_md("b")), "{stored:?}");
}

#[test]
fn skills_installed_later_stay_and_are_listed_crit11_rf23() {
    for mode in [RestoreMode::Ticks, RestoreMode::Full] {
        let (h, mut e) = setup();
        let info = e.snapshot_create(None).unwrap();
        h.skill("~/.claude/skills", "fresh", "Installed later.");
        assert!(e.apply(&ids(&["a", "fresh"]), false).failures.is_empty());
        let fresh = fs::read_to_string(h.p("~/.local/share/skills-control/disabled/claude/fresh/SKILL.md")).unwrap();
        let r = e.snapshot_restore(&info.id, mode, &[]).unwrap();
        assert!(r.failures.is_empty(), "{:?}", r.failures);
        assert_eq!(row(&r.overview, "fresh").tick, Tick::Off, "{mode:?}: untouched");
        assert_eq!(row(&r.overview, "a").tick, Tick::On);
        let after = fs::read_to_string(h.p("~/.local/share/skills-control/disabled/claude/fresh/SKILL.md")).unwrap();
        assert_eq!(after, fresh, "{mode:?}: still where it was");
        assert!(r.notice.contains("fresh"), "{mode:?}: {}", r.notice);
    }
}

#[test]
fn restore_can_be_limited_to_some_harnesses_rf21() {
    let (_h, mut e) = setup();
    let info = e.snapshot_create(None).unwrap();
    assert!(e.apply(&ids(&["a"]), false).failures.is_empty());
    let r = e.snapshot_restore(&info.id, RestoreMode::Ticks, &ids(&["gentle-shell"])).unwrap();
    assert!(r.failures.is_empty(), "{:?}", r.failures);
    let a = row(&r.overview, "a");
    assert_eq!(a.tick, Tick::Mixed);
    assert_eq!(a.active_in, vec!["Gentle Shell".to_string()]);
}

#[test]
fn damaged_snapshot_is_reported_and_nothing_changes_crit12_rs08() {
    for damage in ["truncate", "tamper"] {
        let (h, mut e) = setup();
        let info = e.snapshot_create(None).unwrap();
        assert!(e.apply(&ids(&ALL), false).failures.is_empty());
        let file = archive(h.root(), &info.id);
        match damage {
            "truncate" => {
                let bytes = fs::read(&file).unwrap();
                fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
            }
            _ => {
                let mut es = entries(&file);
                let blob = es.iter_mut().find(|(n, _)| n.starts_with("blobs/")).unwrap();
                blob.1.extend_from_slice(b"tampered");
                write_entries(&file, &es);
            }
        }
        let before = tree(h.root());
        let state = h.read("~/.local/state/skills-control/state.json");
        let snaps = names(&h.p("~/.local/share/skills-control/snapshots"));
        for mode in [RestoreMode::Ticks, RestoreMode::Full] {
            let err = e.snapshot_restore(&info.id, mode, &[]).unwrap_err().to_string();
            assert!(err.contains("dañada"), "{damage}: {err}");
        }
        assert!(e.snapshot_diff(&info.id).unwrap_err().to_string().contains("dañada"));
        assert_eq!(tree(h.root()), before, "{damage}: nothing changed");
        assert_eq!(h.read("~/.local/state/skills-control/state.json"), state);
        assert_eq!(names(&h.p("~/.local/share/skills-control/snapshots")), snaps, "no automatic copy");
    }
}

#[test]
fn restore_keeps_five_newest_automatic_and_every_manual_rf22() {
    let (_h, mut e) = setup();
    let manual = e.snapshot_create(Some("mine")).unwrap();
    let mut autos = Vec::new();
    for _ in 0..6 {
        e.snapshot_restore(&manual.id, RestoreMode::Ticks, &[]).unwrap();
        let newest = e.snapshots().unwrap().into_iter().find(|s| s.automatic).unwrap();
        autos.push(newest.id);
    }
    let list = e.snapshots().unwrap();
    assert!(list.iter().any(|s| s.id == manual.id && !s.automatic));
    let kept: Vec<String> = list.iter().filter(|s| s.automatic).map(|s| s.id.clone()).collect();
    let mut expected: Vec<String> = autos[1..].to_vec();
    expected.reverse();
    assert_eq!(kept, expected, "five newest automatic, newest first");
}
