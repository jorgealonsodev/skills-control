//! Aggregates every harness into the window's view and applies toggles,
//! undo and returned-skill actions. Types here are the UI's JSON contract
//! (`docs/architecture.md`).

use crate::adapters::{self, plugins};
use crate::env::Env;
use crate::error::Result;
use crate::groups::{gentle_ai_note, origin_of, Origin, RepoIndex};
use crate::harness::{execute, Change, Ctx, Detection, Harness, SkillState, Source};
use crate::registry::{LastAction, Registry, Toggled};
use crate::skill::first_sentence;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// RF-12.
pub const NOTICE: &str = "Los cambios se verán en la próxima sesión de cada harness.";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tick {
    On,
    Off,
    Mixed,
    Locked,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HarnessInfo {
    pub id: String,
    pub label: String,
    pub dir: String,
    pub dir_exists: bool,
    pub program: Option<String>,
    pub checked: bool,
    pub read_only: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub tick: Tick,
    pub active_in: Vec<String>,
    pub lock_reason: Option<String>,
    pub note: Option<String>,
    pub other_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: String,
    pub label: String,
    pub kind: String,
    pub plugin: Option<String>,
    pub tick: Tick,
    pub enabled: usize,
    pub total: usize,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Returned {
    pub skill: String,
    /// Harness label.
    pub harness: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub sandbox: bool,
    pub first_run: bool,
    pub can_undo: bool,
    pub undo_label: Option<String>,
    pub harnesses: Vec<HarnessInfo>,
    pub groups: Vec<Group>,
    pub returned: Vec<Returned>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    /// Harness label.
    pub harness: String,
    pub skill: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub applied: usize,
    pub failures: Vec<Failure>,
    pub notice: String,
    pub overview: Overview,
}

/// One harness as scanned now.
pub(crate) struct View {
    pub(crate) det: Detection,
    pub(crate) list: std::result::Result<Vec<SkillState>, String>,
}

/// Effects of one or more toggle passes, saved as a single action.
#[derive(Default)]
pub(crate) struct Batch {
    pub(crate) changes: Vec<Change>,
    pub(crate) toggles: Vec<Toggled>,
    pub(crate) failures: Vec<Failure>,
    pub(crate) applied: usize,
}

impl View {
    pub(crate) fn entries<'a>(&'a self, id: &str) -> Vec<&'a SkillState> {
        match &self.list {
            Ok(l) => l.iter().filter(|e| e.id == id).collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// Whether a harness loads the skill, counting only entries it can toggle;
/// `None` when it has none.
pub(crate) fn harness_state(entries: &[&SkillState]) -> Option<bool> {
    let toggleable: Vec<_> = entries.iter().filter(|e| e.lock.is_none()).collect();
    (!toggleable.is_empty()).then(|| toggleable.iter().any(|e| e.enabled))
}

fn combine(states: impl IntoIterator<Item = bool>) -> Tick {
    let (mut on, mut off) = (false, false);
    for s in states {
        if s {
            on = true
        } else {
            off = true
        }
    }
    match (on, off) {
        (false, false) => Tick::Locked,
        (true, false) => Tick::On,
        (false, true) => Tick::Off,
        (true, true) => Tick::Mixed,
    }
}

fn action_label(on: bool, what: &[String]) -> String {
    let verb = if on { "Activar" } else { "Desactivar" };
    match what {
        [one] => format!("{verb} «{one}»"),
        many => format!("{verb} {} skills", many.len()),
    }
}

fn change_subject(c: &Change) -> String {
    c.subject()
}

pub struct Engine {
    pub(crate) env: Env,
    pub(crate) harnesses: Vec<Box<dyn Harness>>,
    pub(crate) reg: Registry,
    query: Option<String>,
}

impl Engine {
    /// Engine over every harness of the catalogue.
    pub fn new(env: Env) -> Result<Engine> {
        let harnesses = adapters::catalogue(&env);
        Engine::with_harnesses(env, harnesses)
    }

    pub fn with_harnesses(env: Env, harnesses: Vec<Box<dyn Harness>>) -> Result<Engine> {
        let reg = Registry::load(&env)?;
        Ok(Engine { env, harnesses, reg, query: None })
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    pub(crate) fn scan(&self) -> Vec<View> {
        let ctx = Ctx { env: &self.env, moved: &self.reg.moved };
        self.harnesses
            .iter()
            .map(|h| {
                let det = h.detect();
                let list = if det.detected() { h.list(&ctx).map_err(|e| e.to_string()) } else { Ok(Vec::new()) };
                View { det, list }
            })
            .collect()
    }

    fn is_checked(&self, i: usize, views: &[View]) -> bool {
        views[i].det.detected()
            && self.reg.checked.as_ref().is_some_and(|c| c.iter().any(|id| id == self.harnesses[i].id()))
    }

    /// The whole view, rows filtered by name and description (RF-07). The
    /// query is remembered for the overviews returned by later actions.
    pub fn overview(&mut self, query: Option<&str>) -> Overview {
        self.query = query.map(str::trim).filter(|q| !q.is_empty()).map(str::to_lowercase);
        let views = self.scan();
        self.build_overview(&views)
    }

    fn build_overview(&self, views: &[View]) -> Overview {
        let harnesses = self
            .harnesses
            .iter()
            .enumerate()
            .filter(|(i, _)| views[*i].det.detected())
            .map(|(i, h)| HarnessInfo {
                id: h.id().into(),
                label: h.label().into(),
                dir: self.env.tilde(&views[i].det.dir),
                dir_exists: views[i].det.dir_exists,
                program: views[i].det.program.as_ref().map(|p| self.env.tilde(p)),
                checked: self.is_checked(i, views),
                read_only: views[i].list.as_ref().err().cloned(),
            })
            .collect();

        // id → entries from checked harnesses (RF-04: each skill once).
        let mut by_id: BTreeMap<&str, Vec<(usize, &SkillState)>> = BTreeMap::new();
        for (i, v) in views.iter().enumerate() {
            if !self.is_checked(i, views) {
                continue;
            }
            for e in v.list.iter().flatten() {
                by_id.entry(e.id.as_str()).or_default().push((i, e));
            }
        }
        let repos = RepoIndex::load(&self.env);
        let mut grouped: BTreeMap<Origin, Vec<(Row, bool)>> = BTreeMap::new();
        let mut plugin_on: BTreeMap<String, bool> = BTreeMap::new();
        for (id, entries) in &by_id {
            if let Some(q) = &self.query {
                let hit = entries.iter().any(|(_, e)| {
                    e.id.to_lowercase().contains(q)
                        || e.name.to_lowercase().contains(q)
                        || e.description.to_lowercase().contains(q)
                });
                if !hit {
                    continue;
                }
            }
            let origins: BTreeSet<Origin> = entries.iter().map(|(_, e)| origin_of(e, &repos)).collect();
            let winner = origins.iter().next().cloned().unwrap_or(Origin::Own);
            for (_, e) in entries {
                if let Source::Plugin { key } = &e.source {
                    *plugin_on.entry(key.clone()).or_default() |= e.enabled;
                }
            }
            let mut states: Vec<(String, bool)> = Vec::new();
            let mut seen = BTreeSet::new();
            for (i, _) in entries {
                if !seen.insert(*i) {
                    continue;
                }
                let es: Vec<&SkillState> = entries.iter().filter(|(j, _)| j == i).map(|(_, e)| *e).collect();
                if let Some(s) = harness_state(&es) {
                    states.push((self.harnesses[*i].label().to_string(), s));
                }
            }
            let tick = combine(states.iter().map(|(_, s)| *s));
            let active_in = if tick == Tick::Mixed {
                states.iter().filter(|(_, s)| *s).map(|(l, _)| l.clone()).collect()
            } else {
                Vec::new()
            };
            let lock_reason = (tick == Tick::Locked).then(|| entries.iter().find_map(|(_, e)| e.lock.clone())).flatten();
            let active = tick == Tick::On || (tick == Tick::Locked && entries.iter().any(|(_, e)| e.enabled));
            let note = if origins.contains(&Origin::GentleAi) {
                let es: Vec<&SkillState> = entries.iter().map(|(_, e)| *e).collect();
                gentle_ai_note(&self.env, id, &es)
            } else {
                None
            };
            let first = entries[0].1;
            let description = entries.iter().map(|(_, e)| e.description.as_str()).find(|d| !d.is_empty()).unwrap_or("");
            let row = Row {
                id: id.to_string(),
                name: first.name.clone(),
                summary: first_sentence(description),
                tick,
                active_in,
                lock_reason,
                note,
                other_origins: origins.iter().filter(|o| **o != winner).map(Origin::label).collect(),
            };
            grouped.entry(winner).or_default().push((row, active));
        }
        let groups = grouped
            .into_iter()
            .map(|(origin, mut rows)| {
                rows.sort_by_key(|r| r.0.name.to_lowercase());
                let (plugin, tick) = match &origin {
                    Origin::Plugin(key) => {
                        let on = plugin_on.get(key).copied().unwrap_or(false);
                        (Some(key.clone()), if on { Tick::On } else { Tick::Off })
                    }
                    // A mixed row counts as both on and off.
                    _ => (None, combine(rows.iter().flat_map(|(r, _)| match r.tick {
                        Tick::On => vec![true],
                        Tick::Off => vec![false],
                        Tick::Mixed => vec![true, false],
                        Tick::Locked => vec![],
                    }))),
                };
                let enabled = match tick {
                    Tick::On if plugin.is_some() => rows.len(),
                    Tick::Off if plugin.is_some() => 0,
                    _ => rows.iter().filter(|(_, a)| *a).count(),
                };
                Group {
                    key: origin.key(),
                    label: origin.label(),
                    kind: origin.kind().into(),
                    plugin,
                    tick,
                    enabled,
                    total: rows.len(),
                    rows: rows.into_iter().map(|(r, _)| r).collect(),
                }
            })
            .collect();

        Overview {
            sandbox: Env::is_sandbox(),
            first_run: self.reg.checked.is_none(),
            can_undo: self.reg.last_action.is_some(),
            undo_label: self.reg.last_action.as_ref().map(|a| a.label.clone()),
            harnesses,
            groups,
            returned: self.returned(views).into_iter().map(|(i, skill)| Returned {
                skill,
                harness: self.harnesses[i].label().into(),
            }).collect(),
        }
    }

    /// Skills the user disabled that are enabled again on disk (RF-15),
    /// in every detected harness.
    fn returned(&self, views: &[View]) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        for (hid, skills) in &self.reg.disabled {
            let Some(i) = self.harnesses.iter().position(|h| h.id() == hid) else { continue };
            if !views[i].det.detected() {
                continue;
            }
            for skill in skills {
                if harness_state(&views[i].entries(skill)) == Some(true) {
                    out.push((i, skill.clone()));
                }
            }
        }
        out
    }

    /// Remembers the checked harnesses (RF-03).
    pub fn set_checked(&mut self, ids: &[String]) -> Result<Overview> {
        let known: Vec<String> =
            ids.iter().filter(|id| self.harnesses.iter().any(|h| h.id() == id.as_str())).cloned().collect();
        let before = self.reg.checked.replace(known);
        if let Err(e) = self.reg.save(&self.env) {
            self.reg.checked = before;
            return Err(e);
        }
        let views = self.scan();
        Ok(self.build_overview(&views))
    }

    /// Warnings to show before disabling (RF-13): other harnesses that read
    /// a folder that will be moved.
    pub fn plan(&self, skills: &[String], on: bool) -> Plan {
        if on {
            return Plan::default();
        }
        let views = self.scan();
        let targets: BTreeSet<(usize, &str)> = self.targets(&views, skills, on).into_iter().collect();
        // (from, to, dir) → skills
        let mut hits: BTreeMap<(usize, usize, PathBuf), BTreeSet<&str>> = BTreeMap::new();
        for &(i, id) in &targets {
            if !self.harnesses[i].disables_by_moving() {
                continue;
            }
            for e in views[i].entries(id) {
                if e.lock.is_some() || !e.enabled || e.path != e.home_path {
                    continue;
                }
                let Some(dir) = e.home_path.parent() else { continue };
                for (j, h) in self.harnesses.iter().enumerate() {
                    if j == i || targets.contains(&(j, id)) || !views[j].det.detected() {
                        continue;
                    }
                    if !h.read_dirs().iter().any(|d| d == dir) {
                        continue;
                    }
                    if views[j].entries(id).iter().any(|o| o.enabled && o.path == e.path) {
                        hits.entry((i, j, dir.to_path_buf())).or_default().insert(id);
                    }
                }
            }
        }
        let warnings = hits
            .into_iter()
            .map(|((i, j, dir), ids)| {
                let (a, b, dir) = (self.harnesses[i].label(), self.harnesses[j].label(), self.env.tilde(&dir));
                if ids.len() == 1 {
                    let id = ids.into_iter().next().unwrap_or_default();
                    format!("Desactivar «{id}» en {a} también la quitará de {b}, que lee la misma carpeta ({dir}).")
                } else {
                    format!("Desactivar {} skills en {a} también las quitará de {b}, que lee la misma carpeta ({dir}).", ids.len())
                }
            })
            .collect();
        Plan { warnings }
    }

    /// (harness, skill) pairs among checked harnesses that need a change.
    fn targets<'a>(&self, views: &[View], skills: &'a [String], on: bool) -> Vec<(usize, &'a str)> {
        let mut out = Vec::new();
        for id in skills {
            for i in 0..self.harnesses.len() {
                if self.is_checked(i, views) && harness_state(&views[i].entries(id)) == Some(!on) {
                    out.push((i, id.as_str()));
                }
            }
        }
        out
    }

    /// Enables or disables `skills` in the checked harnesses that have them
    /// (RF-09). Failures do not stop the rest (RF-10).
    pub fn apply(&mut self, skills: &[String], on: bool) -> ApplyReport {
        let views = self.scan();
        let targets: Vec<(usize, String)> =
            self.targets(&views, skills, on).into_iter().map(|(i, s)| (i, s.to_string())).collect();
        self.toggle(&views, targets, on, action_label(on, skills))
    }

    fn toggle(&mut self, views: &[View], targets: Vec<(usize, String)>, on: bool, label: String) -> ApplyReport {
        let mut b = Batch::default();
        self.toggle_into(views, targets, on, &mut b);
        if !b.changes.is_empty() {
            self.reg.last_action = Some(LastAction { label, changes: b.changes, toggles: b.toggles });
        }
        self.finish(b.applied, b.failures)
    }

    /// Switches `targets` through each harness's own mechanism, adding the
    /// effects to `b` (the caller saves them as the last action).
    pub(crate) fn toggle_into(&mut self, views: &[View], targets: Vec<(usize, String)>, on: bool, b: &mut Batch) {
        let Batch { changes, toggles, failures, applied } = b;
        for (i, id) in targets {
            let entries = views[i].entries(&id);
            if harness_state(&entries) != Some(!on) {
                continue;
            }
            let h = &self.harnesses[i];
            let mut ok = true;
            for e in entries.iter().filter(|e| e.lock.is_none() && e.enabled != on) {
                let res = {
                    let ctx = Ctx { env: &self.env, moved: &self.reg.moved };
                    h.set_enabled(&ctx, e, on)
                };
                match res {
                    Ok(cs) => {
                        for c in cs {
                            self.reg.record(&self.env, &c);
                            changes.push(c);
                        }
                    }
                    Err(err) => {
                        ok = false;
                        failures.push(Failure { harness: h.label().into(), skill: id.clone(), error: err.to_string() });
                    }
                }
            }
            if ok {
                *applied += 1;
                let was_disabled = self.reg.is_disabled(h.id(), &id);
                toggles.push(Toggled { harness: h.id().into(), skill: id.clone(), on, was_disabled });
                self.reg.set_disabled(h.id(), &id, !on);
            }
        }
    }

    pub(crate) fn finish(&mut self, applied: usize, mut failures: Vec<Failure>) -> ApplyReport {
        // Same-name entries of a by-name harness share one config write:
        // report each identical failure once (L8).
        let mut seen = BTreeSet::new();
        failures.retain(|f| seen.insert((f.harness.clone(), f.skill.clone(), f.error.clone())));
        if let Err(e) = self.reg.save(&self.env) {
            failures.push(Failure { harness: "Skills Control".into(), skill: String::new(), error: e.to_string() });
        }
        let views = self.scan();
        ApplyReport { applied, failures, notice: NOTICE.into(), overview: self.build_overview(&views) }
    }

    /// Switches a whole Claude Code plugin (`name@marketplace`).
    pub fn set_plugin(&mut self, plugin: &str, on: bool) -> ApplyReport {
        let res = {
            let ctx = Ctx { env: &self.env, moved: &self.reg.moved };
            plugins::set_plugin(&ctx, plugin, on)
        };
        let label = format!("{} el plugin {}", if on { "Activar" } else { "Desactivar" }, plugins::plugin_name(plugin));
        match res {
            Ok(Some(change)) => {
                self.reg.last_action = Some(LastAction { label, changes: vec![change], toggles: Vec::new() });
                self.finish(1, Vec::new())
            }
            Ok(None) => self.finish(0, Vec::new()),
            Err(e) => {
                let f = Failure { harness: "Claude Code".into(), skill: plugin.into(), error: e.to_string() };
                self.finish(0, vec![f])
            }
        }
    }

    /// Reverts the whole last action, newest change first (RF-11). Changes
    /// that cannot be reverted stay as the last action.
    pub fn undo(&mut self) -> ApplyReport {
        let Some(action) = self.reg.last_action.take() else { return self.finish(0, Vec::new()) };
        let mut failures = Vec::new();
        let mut failed = Vec::new();
        let mut applied = 0;
        for c in action.changes.iter().rev() {
            let h = self.harnesses.iter().find(|h| h.id() == c.harness());
            let res = {
                let ctx = Ctx { env: &self.env, moved: &self.reg.moved };
                match h {
                    Some(h) => h.revert(&ctx, c),
                    None => execute(&ctx, &c.inverse()).map(|_| ()),
                }
            };
            match res {
                Ok(()) => {
                    applied += 1;
                    self.reg.record(&self.env, &c.inverse());
                }
                Err(e) => {
                    let label = h.map(|h| h.label().to_string()).unwrap_or_else(|| c.harness().to_string());
                    failures.push(Failure { harness: label, skill: change_subject(c), error: e.to_string() });
                    failed.push(c.clone());
                }
            }
        }
        for t in &action.toggles {
            self.reg.set_disabled(&t.harness, &t.skill, t.was_disabled);
        }
        if !failed.is_empty() {
            failed.reverse();
            self.reg.last_action = Some(LastAction { label: action.label, changes: failed, toggles: Vec::new() });
        }
        self.finish(applied, failures)
    }

    /// "Desactivar otra vez" (RF-16): disables every returned skill again.
    pub fn disable_returned(&mut self) -> ApplyReport {
        let views = self.scan();
        let targets = self.returned(&views);
        let skills: BTreeSet<String> = targets.iter().map(|(_, s)| s.clone()).collect();
        let label = action_label(false, &skills.into_iter().collect::<Vec<_>>());
        self.toggle(&views, targets, false, label)
    }

    /// Dismissing the warning: returned skills count as enabled (RF-16).
    pub fn dismiss_returned(&mut self) -> Result<()> {
        let views = self.scan();
        for (i, skill) in self.returned(&views) {
            let id = self.harnesses[i].id().to_string();
            self.reg.set_disabled(&id, &skill, false);
        }
        self.reg.save(&self.env)
    }
}
