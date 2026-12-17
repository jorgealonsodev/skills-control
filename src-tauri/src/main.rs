// Skills Control window: thin Tauri commands over `skills-control-core`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use skills_control_core::engine::{ApplyReport, Engine, Keep, Overview, Plan};
use skills_control_core::snapshot::{RestoreMode, SnapshotDiff, SnapshotInfo};
use skills_control_core::Env;
use std::sync::Mutex;
use tauri::State;

struct App(Mutex<Engine>);

type Res<T> = Result<T, String>;

fn with<T>(app: &State<App>, f: impl FnOnce(&mut Engine) -> skills_control_core::Result<T>) -> Res<T> {
    let mut engine = app.0.lock().map_err(|_| "estado interno bloqueado".to_string())?;
    f(&mut engine).map_err(|e| e.to_string())
}

#[tauri::command]
fn overview(app: State<App>, query: Option<String>) -> Res<Overview> {
    with(&app, |e| Ok(e.overview(query.as_deref())))
}

#[tauri::command]
fn set_checked(app: State<App>, ids: Vec<String>) -> Res<Overview> {
    with(&app, |e| e.set_checked(&ids))
}

#[tauri::command]
fn plan(app: State<App>, skills: Vec<String>, on: bool) -> Res<Plan> {
    with(&app, |e| Ok(e.plan(&skills, on)))
}

#[tauri::command]
fn apply(app: State<App>, skills: Vec<String>, on: bool) -> Res<ApplyReport> {
    with(&app, |e| Ok(e.apply(&skills, on)))
}

#[tauri::command]
fn set_plugin(app: State<App>, plugin: String, on: bool) -> Res<ApplyReport> {
    with(&app, |e| Ok(e.set_plugin(&plugin, on)))
}

#[tauri::command]
fn undo(app: State<App>) -> Res<ApplyReport> {
    with(&app, |e| Ok(e.undo()))
}

/// RS-03: `keep` is "current" or "disabled".
#[tauri::command]
fn resolve_conflict(app: State<App>, skill: String, harness: String, keep: Keep) -> Res<ApplyReport> {
    with(&app, |e| Ok(e.resolve_conflict(&skill, &harness, keep)))
}

#[tauri::command]
fn disable_returned(app: State<App>) -> Res<ApplyReport> {
    with(&app, |e| Ok(e.disable_returned()))
}

#[tauri::command]
fn dismiss_returned(app: State<App>) -> Res<()> {
    with(&app, |e| e.dismiss_returned())
}

#[tauri::command]
fn snapshots_list(app: State<App>) -> Res<Vec<SnapshotInfo>> {
    with(&app, |e| e.snapshots())
}

#[tauri::command]
fn snapshot_create(app: State<App>, name: Option<String>) -> Res<SnapshotInfo> {
    with(&app, |e| e.snapshot_create(name.as_deref()))
}

#[tauri::command]
fn snapshot_diff(app: State<App>, id: String) -> Res<SnapshotDiff> {
    with(&app, |e| e.snapshot_diff(&id))
}

#[tauri::command]
fn snapshot_restore(app: State<App>, id: String, mode: RestoreMode, harnesses: Vec<String>) -> Res<ApplyReport> {
    with(&app, |e| e.snapshot_restore(&id, mode, &harnesses))
}

#[tauri::command]
fn snapshot_delete(app: State<App>, id: String) -> Res<()> {
    with(&app, |e| e.snapshot_delete(&id))
}

fn main() {
    let engine = Engine::new(Env::from_system()).expect("no se pudo iniciar Skills Control");
    tauri::Builder::default()
        .manage(App(Mutex::new(engine)))
        .invoke_handler(tauri::generate_handler![
            overview,
            set_checked,
            plan,
            apply,
            set_plugin,
            undo,
            resolve_conflict,
            disable_returned,
            dismiss_returned,
            snapshots_list,
            snapshot_create,
            snapshot_diff,
            snapshot_restore,
            snapshot_delete
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar la ventana");
}
