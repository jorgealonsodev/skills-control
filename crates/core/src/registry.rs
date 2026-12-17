//! `~/.local/state/skills-control/state.json`: checked harnesses, skills
//! the user disabled (RF-14), moved folders and the last action (RF-11).

use crate::env::Env;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::harness::{Change, MovedRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One skill switched in one harness by an action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Toggled {
    pub harness: String,
    pub skill: String,
    pub on: bool,
    /// Whether the registry listed it as user-disabled before the action.
    pub was_disabled: bool,
}

/// The last action, undone as a whole.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LastAction {
    pub label: String,
    pub changes: Vec<Change>,
    #[serde(default)]
    pub toggles: Vec<Toggled>,
    /// True when these are the changes a failed undo could not revert: only
    /// then does resolving a conflict keep them undoable (R4-001).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed_undo: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    #[serde(default = "version")]
    pub version: u32,
    /// `None` until the user chooses (first run, RF-03).
    pub checked: Option<Vec<String>>,
    /// Harness id → skills the user disabled there.
    #[serde(default)]
    pub disabled: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub moved: Vec<MovedRecord>,
    pub last_action: Option<LastAction>,
    /// Set by [`Registry::load`] when a migration could not be saved; the
    /// engine shows it as the overview's `startupNotice` (R4-002).
    #[serde(skip)]
    pub load_notice: Option<String>,
}

fn version() -> u32 {
    1
}

impl Registry {
    /// Reads the registry; a missing file is a first run.
    pub fn load(env: &Env) -> Result<Registry> {
        let file = env.state_file();
        let text = fsutil::read_optional(&file)?;
        if text.trim().is_empty() {
            return Ok(Registry { version: 1, ..Default::default() });
        }
        let mut reg: Registry = serde_json::from_str(&text).map_err(|e| Error::format(&file, e.to_string()))?;
        let mut migrated = false;
        if let Some(a) = reg.last_action.as_mut() {
            let dir = env.data_dir.join("config-backups");
            for c in &mut a.changes {
                migrated |= c.migrate_legacy_before(&dir);
            }
        }
        // Best effort: saved at once when possible; if state.json cannot be
        // written the migrated registry stays in memory, the failure is told
        // at startup and the next launch reuses the same copy (its SHA-256
        // matches), so the load never fails.
        if migrated {
            if let Err(e) = reg.save(env) {
                reg.load_notice = Some(format!(
                    "No se pudo guardar el estado actualizado en {}: {e}. Se volverá a intentar en el próximo arranque.",
                    env.tilde(&file)
                ));
            }
        }
        Ok(reg)
    }

    pub fn save(&self, env: &Env) -> Result<()> {
        fsutil::create_private_dir(&env.state_dir)?;
        let text = serde_json::to_string_pretty(self).map_err(|e| Error::Message(e.to_string()))?;
        fsutil::atomic_write(&env.state_file(), &(text + "\n"), None)?;
        Ok(())
    }

    /// Keeps moved-folder records in step with a change done on disk.
    pub fn record(&mut self, env: &Env, change: &Change) {
        if let Change::Record { harness, skill, from, to, added } = change {
            self.moved.retain(|m| &m.to != to);
            if *added {
                self.moved.push(MovedRecord { harness: harness.clone(), skill: skill.clone(), from: from.clone(), to: to.clone() });
            }
            return;
        }
        if let Change::Moved { harness, skill, from, to } = change {
            let store = env.disabled_dir();
            if to.starts_with(&store) {
                self.moved.push(MovedRecord { harness: harness.clone(), skill: skill.clone(), from: from.clone(), to: to.clone() });
            } else if from.starts_with(&store) {
                self.moved.retain(|m| &m.to != from);
            }
        }
    }

    /// After a failed change: when it is [`Error::PartialMove`], the
    /// registry follows the full copy (RS-01). Into the disabled store, the
    /// full copy is recorded so it stays listed and can be moved back; out
    /// of it (moving back, R3-undo-partial-not-recorded), the record of the
    /// incomplete original is dropped, so the app sees the full copy in the
    /// harness folder. Any other error changes nothing.
    pub fn keep_partial(&mut self, env: &Env, harness: &str, skill: &str, err: &Error) {
        if let Error::PartialMove { from, to, .. } = err {
            let store = env.disabled_dir();
            if to.starts_with(&store) && !self.moved.iter().any(|m| &m.to == to) {
                let rec = MovedRecord { harness: harness.into(), skill: skill.into(), from: from.clone(), to: to.clone() };
                self.moved.push(rec);
            } else if from.starts_with(&store) && !to.starts_with(&store) {
                self.moved.retain(|m| &m.to != from);
            }
        }
    }

    pub fn is_disabled(&self, harness: &str, skill: &str) -> bool {
        self.disabled.get(harness).is_some_and(|s| s.contains(skill))
    }

    pub fn set_disabled(&mut self, harness: &str, skill: &str, disabled: bool) {
        if disabled {
            self.disabled.entry(harness.to_string()).or_default().insert(skill.to_string());
        } else if let Some(set) = self.disabled.get_mut(harness) {
            set.remove(skill);
            if set.is_empty() {
                self.disabled.remove(harness);
            }
        }
    }
}
