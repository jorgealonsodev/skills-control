//! Compares a snapshot with what is on disk now (RF-19). Used by the diff
//! shown to the user and by restore, so both always agree.

use super::archive::{Manifest, SkillRecord};
use super::capture::capture;
use super::Item;
use crate::adapters::plugins;
use crate::engine::{harness_state, Engine, View};
use crate::harness::{SkillState, Source};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct Plan {
    /// (harness index, skill): restoring would switch it on / off.
    pub enable: Vec<(usize, String)>,
    pub disable: Vec<(usize, String)>,
    /// Stored entries with no folder now.
    pub missing: Vec<(usize, SkillRecord)>,
    /// Stored entries whose content differs; with their current path.
    pub modified: Vec<(usize, SkillRecord, PathBuf)>,
    /// Skills that were not in the snapshot (RF-23).
    pub new_since: Vec<(usize, String)>,
    /// (harness index, plugin key, enabled in the snapshot).
    pub plugins: Vec<(usize, String, bool)>,
}

/// Entries a snapshot stores: folders that can be toggled (not built-in
/// ones, not plugin files).
pub(crate) fn stored(e: &SkillState) -> bool {
    e.lock.is_none() && e.source == Source::Dir
}

impl Engine {
    /// The plan for the harnesses at `only` (indices) that are detected now.
    pub(crate) fn plan_restore(&self, views: &[View], m: &Manifest, only: &[usize]) -> Plan {
        let mut plan = Plan::default();
        let mut hashes: HashMap<PathBuf, Option<String>> = HashMap::new();
        for &i in only {
            let h = &self.harnesses[i];
            let Ok(list) = &views[i].list else { continue };
            if !views[i].det.detected() {
                continue;
            }
            let recs: Vec<&SkillRecord> =
                m.harnesses.iter().filter(|r| r.id == h.id()).flat_map(|r| &r.skills).collect();
            let ids: BTreeSet<&str> = recs.iter().map(|r| r.id.as_str()).collect();
            for id in &ids {
                let mine: Vec<&&SkillRecord> = recs.iter().filter(|r| r.id == *id).collect();
                for rec in &mine {
                    let home = self.env.expand(&rec.home_path);
                    match list.iter().find(|e| stored(e) && e.home_path == home) {
                        None => plan.missing.push((i, (**rec).clone())),
                        Some(e) => {
                            let now = hashes
                                .entry(e.path.clone())
                                .or_insert_with(|| capture(&e.path, &mut HashMap::new()).ok().map(|c| c.hash()));
                            if now.as_deref() != Some(rec.hash.as_str()) {
                                plan.modified.push((i, (**rec).clone(), e.path.clone()));
                            }
                        }
                    }
                }
                let was_on = mine.iter().any(|r| r.enabled);
                match harness_state(&views[i].entries(id)) {
                    Some(on) if on != was_on => {
                        let side = if was_on { &mut plan.enable } else { &mut plan.disable };
                        side.push((i, id.to_string()));
                    }
                    _ => {}
                }
            }
            let fresh: BTreeSet<&str> =
                list.iter().filter(|e| stored(e) && !ids.contains(e.id.as_str())).map(|e| e.id.as_str()).collect();
            plan.new_since.extend(fresh.into_iter().map(|id| (i, id.to_string())));
            if h.id() == plugins::HARNESS && !m.plugins.is_empty() {
                let now = plugins::plugins(&self.env).unwrap_or_default();
                for p in &m.plugins {
                    if now.iter().any(|n| n.key == p.key && n.enabled != p.enabled) {
                        plan.plugins.push((i, p.key.clone(), p.enabled));
                    }
                }
            }
        }
        plan
    }

    /// Items with harness labels, sorted, each once.
    pub(crate) fn items<'a>(&self, pairs: impl IntoIterator<Item = (usize, &'a str)>) -> Vec<Item> {
        let set: BTreeSet<Item> = pairs
            .into_iter()
            .map(|(i, s)| Item { skill: s.to_string(), harness: self.harnesses[i].label().to_string() })
            .collect();
        set.into_iter().collect()
    }
}
