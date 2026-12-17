//! Snapshots (PRD §6 RF-17…RF-24, RS-07…RS-09): one `.tar.zst` per copy
//! under `~/.local/share/skills-control/snapshots/`, with a SHA-256 manifest
//! and deduplicated blobs. See `docs/snapshots.md` for the format.

mod archive;
mod capture;
mod plan;

use crate::adapters::plugins;
use crate::engine::{ApplyReport, Batch, Engine, Failure, NOTICE};
use crate::error::{Error, Result};
use crate::fsutil;
use crate::harness::Ctx;
use crate::registry::LastAction;
use archive::{HarnessRecord, Manifest, PluginRecord, SkillRecord, FORMAT_VERSION};
use capture::{capture, materialize, resolve, Captured};
use plan::stored;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Automatic copies kept (RF-22); manual ones are never removed.
pub const KEEP_AUTOMATIC: usize = 5;

/// Name of the copy made on the first launch in a home (T10).
pub const INITIAL_NAME: &str = "Estado inicial";

/// One copy in the list (newest first).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub id: String,
    pub name: String,
    /// RFC 3339, local time.
    pub created_at: String,
    pub automatic: bool,
    /// The "Estado inicial" copy of the first launch: not `automatic`, so
    /// the retention never removes it; it can be deleted by hand.
    pub initial: bool,
    /// Distinct skills stored.
    pub skill_count: usize,
}

/// A skill in a harness. `harness` is the harness label, like the rest of
/// the core's reports; plugin entries use `name@marketplace` as `skill`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub skill: String,
    pub harness: String,
}

/// What restoring would change (RF-19).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiff {
    pub enable: Vec<Item>,
    pub disable: Vec<Item>,
    pub missing: Vec<Item>,
    pub modified: Vec<Item>,
    pub new_since: Vec<Item>,
}

/// RF-20: only the ticks (default) or ticks and content.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RestoreMode {
    #[default]
    Ticks,
    Full,
}

fn info(m: &Manifest) -> SnapshotInfo {
    let skills: BTreeSet<&str> = m.harnesses.iter().flat_map(|h| &h.skills).map(|s| s.id.as_str()).collect();
    SnapshotInfo {
        id: m.id.clone(),
        name: m.name.clone(),
        created_at: m.created_at.clone(),
        automatic: m.automatic,
        initial: m.initial,
        skill_count: skills.len(),
    }
}

fn not_found() -> Error {
    Error::Message("Esa copia ya no existe.".into())
}

impl Engine {
    /// Copies in the folder, newest first. Temporary files never appear (RS-08).
    pub fn snapshots(&self) -> Result<Vec<SnapshotInfo>> {
        Ok(self.manifests().iter().map(info).collect())
    }

    /// RF-17, RF-18: every detected harness, checked or not.
    pub fn snapshot_create(&mut self, name: Option<&str>) -> Result<SnapshotInfo> {
        self.write_snapshot(name, false, false)
    }

    /// T10 (RS-01): on the first launch in a home, a copy of every detected
    /// harness before any change is possible. Never fails: an error is kept
    /// for the overview. `state.json` is then written so later launches
    /// know the home was seen.
    pub(crate) fn initial_snapshot(&mut self) {
        let made = self.manifests().iter().any(|m| m.initial);
        match if made { Ok(()) } else { self.write_snapshot(Some(INITIAL_NAME), false, true).map(drop) } {
            Ok(()) => {
                let _ = self.reg.save(&self.env);
            }
            Err(e) => {
                self.startup_notice = Some(format!(
                    "No se pudo hacer la copia «{INITIAL_NAME}» de tus skills: {e}. Puedes hacer una copia a mano en Copias."
                ));
            }
        }
    }

    /// RF-19. The archive is fully verified first.
    pub fn snapshot_diff(&self, id: &str) -> Result<SnapshotDiff> {
        let loaded = archive::read(&self.snapshot_path(id)?)?;
        let views = self.scan();
        let all: Vec<usize> = (0..self.harnesses.len()).collect();
        let p = self.plan_restore(&views, &loaded.manifest, &all);
        let plugin = |on: bool| p.plugins.iter().filter(move |x| x.2 == on).map(|(i, k, _)| (*i, k.as_str()));
        Ok(SnapshotDiff {
            enable: self.items(p.enable.iter().map(|(i, s)| (*i, s.as_str())).chain(plugin(true))),
            disable: self.items(p.disable.iter().map(|(i, s)| (*i, s.as_str())).chain(plugin(false))),
            missing: self.items(p.missing.iter().map(|(i, r)| (*i, r.id.as_str()))),
            modified: self.items(p.modified.iter().map(|(i, r, _)| (*i, r.id.as_str()))),
            new_since: self.items(p.new_since.iter().map(|(i, s)| (*i, s.as_str()))),
        })
    }

    /// RF-24: removes only the archive.
    pub fn snapshot_delete(&mut self, id: &str) -> Result<()> {
        let path = self.snapshot_path(id)?;
        if !path.is_file() {
            return Err(not_found());
        }
        fs::remove_file(&path).map_err(|e| Error::io(&path, e))
    }

    fn snapshot_path(&self, id: &str) -> Result<PathBuf> {
        let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !ok {
            return Err(not_found());
        }
        Ok(self.env.snapshots_dir().join(format!("{id}.tar.zst")))
    }

    /// Readable manifests, newest first.
    fn manifests(&self) -> Vec<Manifest> {
        let Ok(rd) = fs::read_dir(self.env.snapshots_dir()) else { return Vec::new() };
        let mut out: Vec<Manifest> = rd
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                !n.starts_with('.') && n.ends_with(".tar.zst")
            })
            .filter_map(|e| archive::read_manifest(&e.path()).ok())
            .collect();
        out.sort_by(|a, b| b.id.cmp(&a.id));
        out
    }

    fn write_snapshot(&self, name: Option<&str>, automatic: bool, initial: bool) -> Result<SnapshotInfo> {
        let views = self.scan();
        let now = chrono::Local::now();
        let name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from)
            .unwrap_or_else(|| now.format("%Y-%m-%d %H:%M:%S").to_string());
        let dir = self.env.snapshots_dir();
        let base = now.format("%Y%m%d-%H%M%S-%3f").to_string();
        let mut id = base.clone();
        let mut n = 1;
        while fsutil::exists(&dir.join(format!("{id}.tar.zst"))) || fsutil::exists(&dir.join(format!(".{id}.tar.zst.tmp"))) {
            id = format!("{base}-{n}");
            n += 1;
        }
        let mut blobs = HashMap::new();
        let mut cache: HashMap<PathBuf, Captured> = HashMap::new();
        let mut harnesses = Vec::new();
        let mut with_plugins = false;
        for (i, h) in self.harnesses.iter().enumerate() {
            let Ok(list) = &views[i].list else { continue };
            if !views[i].det.detected() {
                continue;
            }
            with_plugins |= h.id() == plugins::HARNESS;
            let mut skills = Vec::new();
            for e in list.iter().filter(|e| stored(e)) {
                let c = match cache.get(&e.path) {
                    Some(c) => c.clone(),
                    None => {
                        let c = capture(&e.path, &mut blobs)?;
                        cache.insert(e.path.clone(), c.clone());
                        c
                    }
                };
                skills.push(SkillRecord {
                    id: e.id.clone(),
                    path: self.env.tilde(&e.path),
                    home_path: self.env.tilde(&e.home_path),
                    enabled: e.enabled,
                    hash: c.hash(),
                    link_target: c.link_target,
                    files: c.files,
                });
            }
            harnesses.push(HarnessRecord { id: h.id().into(), label: h.label().into(), skills });
        }
        let plugins = if with_plugins {
            plugins::plugins(&self.env)?.into_iter().map(|p| PluginRecord { key: p.key, enabled: p.enabled }).collect()
        } else {
            Vec::new()
        };
        let manifest = Manifest {
            format_version: FORMAT_VERSION,
            id,
            name,
            created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
            automatic,
            initial,
            harnesses,
            plugins,
            blobs: blobs.iter().map(|(k, v)| (k.clone(), v.len() as u64)).collect(),
        };
        archive::write(&dir, &manifest, &blobs)?;
        Ok(info(&manifest))
    }
}

impl Engine {
    /// RF-20…RF-23. Verifies the archive and makes an automatic copy before
    /// changing anything; a damaged archive changes nothing (RS-08). The
    /// tick changes are saved as one action, so Deshacer reverts them all.
    pub fn snapshot_restore(&mut self, id: &str, mode: RestoreMode, harnesses: &[String]) -> Result<ApplyReport> {
        let loaded = archive::read(&self.snapshot_path(id)?)?;
        let only = self.selection(harnesses);
        let m = &loaded.manifest;
        self.write_snapshot(Some(&format!("Automática antes de restaurar «{}»", m.name)), true, false)?;
        self.prune_automatic();

        let mut b = Batch::default();
        let mut content = 0;
        if mode == RestoreMode::Full {
            // Records of moved folders that no longer exist are stale.
            self.reg.moved.retain(|r| fsutil::exists(&r.to));
            let views = self.scan();
            let p = self.plan_restore(&views, m, &only);
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
            let replaced = self.env.data_dir.join("replaced").join(stamp);
            let mut done: HashSet<PathBuf> = HashSet::new();
            let missing = p.missing.iter().map(|(i, r)| (*i, r, self.env.expand(&r.home_path), false));
            let modified = p.modified.iter().map(|(i, r, cur)| (*i, r, cur.clone(), true));
            for (i, rec, at, is_modified) in missing.chain(modified).collect::<Vec<_>>() {
                if !done.insert(at.clone()) {
                    continue;
                }
                let res = if is_modified {
                    replace(&at, rec, &replaced.join(self.harnesses[i].id()), &loaded.blobs)
                } else if fsutil::exists(&at) {
                    continue;
                } else {
                    materialize(&at, &rec.link_target, &rec.files, &loaded.blobs).map(|()| true)
                };
                match res {
                    Ok(changed) => content += usize::from(changed),
                    Err(e) => b.failures.push(Failure {
                        harness: self.harnesses[i].label().into(),
                        skill: rec.id.clone(),
                        error: e.to_string(),
                    }),
                }
            }
        }

        let views = self.scan();
        let p = self.plan_restore(&views, m, &only);
        self.toggle_into(&views, p.disable.clone(), false, &mut b);
        self.toggle_into(&views, p.enable.clone(), true, &mut b);
        for (i, key, on) in &p.plugins {
            let res = {
                let ctx = Ctx { env: &self.env, moved: &self.reg.moved };
                plugins::set_plugin(&ctx, key, *on)
            };
            match res {
                Ok(Some(c)) => {
                    b.changes.push(c);
                    b.applied += 1;
                }
                Ok(None) => {}
                Err(e) => b.failures.push(Failure {
                    harness: self.harnesses[*i].label().into(),
                    skill: key.clone(),
                    error: e.to_string(),
                }),
            }
        }
        if !b.changes.is_empty() {
            let label = format!("Restaurar la copia «{}»", m.name);
            self.reg.last_action = Some(LastAction { label, changes: b.changes, toggles: b.toggles, failed_undo: false });
        } else if content > 0 {
            // Older actions no longer match what is on disk.
            self.reg.last_action = None;
        }
        let fresh = self.items(p.new_since.iter().map(|(i, s)| (*i, s.as_str())));
        let mut report = self.report(b.applied + content, b.failures, b.conflicts);
        if !fresh.is_empty() {
            let list: Vec<String> = fresh.iter().map(|it| format!("{} ({})", it.skill, it.harness)).collect();
            report.notice = format!("{NOTICE} No se han tocado las skills instaladas después de la copia: {}.", list.join(", "));
        }
        Ok(report)
    }

    /// Harness indices named by id or label; empty means all (RF-21).
    fn selection(&self, names: &[String]) -> Vec<usize> {
        (0..self.harnesses.len())
            .filter(|&i| {
                let h = &self.harnesses[i];
                names.is_empty() || names.iter().any(|n| n == h.id() || n == h.label())
            })
            .collect()
    }

    /// Keeps the newest automatic copies (RF-22); the initial copy is never
    /// removed here (T10).
    fn prune_automatic(&self) {
        for m in self.manifests().iter().filter(|m| m.automatic && !m.initial).skip(KEEP_AUTOMATIC) {
            if let Ok(p) = self.snapshot_path(&m.id) {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Puts the stored version of a modified skill at `cur`. The current one is
/// moved to `keep` first, never deleted (RS-01). For a linked skill only the
/// link itself is restored: the folder it points to is the user's and is
/// never rewritten (A3); it is rebuilt from the copy only if it is gone.
/// Returns whether anything changed.
fn replace(cur: &Path, rec: &SkillRecord, keep: &Path, blobs: &HashMap<String, Vec<u8>>) -> Result<bool> {
    let keep_entry = |from: &Path, name: &str| fsutil::move_entry(from, &fsutil::free_path(keep, name));
    let is_link = fs::symlink_metadata(cur).is_ok_and(|m| m.file_type().is_symlink());
    match (&rec.link_target, is_link) {
        (Some(t), true) => {
            let now = fs::read_link(cur).map_err(|e| Error::io(cur, e))?;
            if now == Path::new(t) {
                let target = resolve(cur, t);
                if fsutil::exists(&target) {
                    return Ok(false);
                }
                materialize(&target, &None, &rec.files, blobs)?;
                return Ok(true);
            }
            keep_entry(cur, &format!("{}.enlace", rec.id))?;
            materialize(cur, &rec.link_target, &rec.files, blobs)?;
            Ok(true)
        }
        _ => {
            keep_entry(cur, &rec.id)?;
            materialize(cur, &rec.link_target, &rec.files, blobs)?;
            Ok(true)
        }
    }
}
