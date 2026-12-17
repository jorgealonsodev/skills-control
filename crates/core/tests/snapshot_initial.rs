//! T10: the "Estado inicial" copy made on the first launch in a home
//! (no state.json yet), kept forever by the automatic retention (RS-01).
mod common;
#[path = "snapshot_helpers.rs"]
mod helpers;

use common::*;
use helpers::*;
use skills_control_core::snapshot::{RestoreMode, SnapshotInfo};
use skills_control_core::Engine;
use std::fs;

const STATE: &str = "~/.local/state/skills-control/state.json";
const NAME: &str = "Estado inicial";

fn initials(list: &[SnapshotInfo]) -> Vec<&SnapshotInfo> {
    list.iter().filter(|s| s.initial).collect()
}

#[test]
fn first_run_makes_one_initial_copy_of_every_detected_harness() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.engine();
    let list = e.snapshots().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    let s = &list[0];
    assert_eq!(s.name, NAME);
    assert!(s.initial && !s.automatic, "{s:?}");
    // a, b, linked, c, shared: both harnesses, though none is checked yet.
    assert_eq!(s.skill_count, 5);
    assert_eq!(e.overview(None).startup_notice, None);
    assert!(h.p(STATE).is_file(), "first run recorded");

    // Second launch, also before the user checks anything.
    let e2 = h.engine();
    assert_eq!(e2.snapshots().unwrap(), list, "not made again");
    let mut e3 = h.checked(&["claude"]);
    e3.apply(&ids(&["b"]), false);
    let e4 = h.engine();
    assert_eq!(initials(&e4.snapshots().unwrap()).len(), 1);
}

#[test]
fn home_with_state_already_gets_no_initial_copy() {
    let h = Home::new();
    fixture(h.root());
    h.write(STATE, "{\"version\":1,\"checked\":[\"claude\"],\"lastAction\":null}\n");
    let e = h.engine();
    assert!(e.snapshots().unwrap().is_empty());
}

#[test]
fn initial_copy_survives_retention_and_can_be_deleted_by_hand() {
    let h = Home::new();
    fixture(h.root());
    let mut e = h.checked(&["claude", "gentle-shell"]);
    let initial = e.snapshots().unwrap()[0].clone();
    assert!(initial.initial);
    let manual = e.snapshot_create(Some("mine")).unwrap();
    for _ in 0..7 {
        e.snapshot_restore(&manual.id, RestoreMode::Ticks, &[]).unwrap();
    }
    let list = e.snapshots().unwrap();
    assert_eq!(list.iter().filter(|s| s.automatic).count(), 5, "{list:?}");
    assert_eq!(initials(&list), vec![&initial], "never pruned");
    // Restoring the initial copy keeps it too.
    e.snapshot_restore(&initial.id, RestoreMode::Ticks, &[]).unwrap();
    assert_eq!(initials(&e.snapshots().unwrap()).len(), 1);

    e.snapshot_delete(&initial.id).unwrap();
    assert!(initials(&e.snapshots().unwrap()).is_empty());
    assert!(!archive(h.root(), &initial.id).exists());
    let e2 = h.engine();
    assert!(initials(&e2.snapshots().unwrap()).is_empty(), "not made again after deleting it");
}

#[test]
fn failing_initial_copy_never_blocks_startup_and_is_reported() {
    let h = Home::new();
    fixture(h.root());
    // The data folder cannot be created: a file is in its place.
    h.write("~/.local/share/skills-control", "not a folder");
    let mut e = Engine::new(h.env()).expect("startup never fails because of the initial copy");
    let o = e.overview(None);
    let notice = o.startup_notice.clone().expect("the overview reports it");
    assert!(notice.starts_with("No se pudo hacer la copia «Estado inicial»"), "{notice}");
    assert!(o.first_run);
    assert_eq!(fs::read_to_string(h.p("~/.local/share/skills-control")).unwrap(), "not a folder");
    // The notice stays on later overviews of the same session.
    assert!(e.overview(None).startup_notice.is_some());
}
