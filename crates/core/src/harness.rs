//! The `Harness` interface (PRD §10) and the types adapters exchange with the
//! engine. `Change` is self-describing so undo works after a restart.

use crate::env::Env;
use crate::error::{Error, Result};
use crate::{fsutil, jsonedit};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What was found on disk for a harness (RF-01, RF-02).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    /// The harness's own skills folder (the first one that exists, else the first).
    pub dir: PathBuf,
    pub dir_exists: bool,
    /// Program found on the PATH, if any.
    pub program: Option<PathBuf>,
}

impl Detection {
    /// Shown in the window: its folder or its program exists.
    pub fn detected(&self) -> bool {
        self.dir_exists || self.program.is_some()
    }
}

/// Where a listed skill comes from inside a harness.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    /// A folder in one of the harness's read dirs (or moved out of one).
    Dir,
    /// Ships with the harness itself (PRD §7 "De serie").
    Builtin,
    /// Part of a Claude Code plugin, `key` = `name@marketplace`.
    Plugin { key: String },
}

/// One skill as one harness sees it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillState {
    pub harness: String,
    /// Folder name; the identity across harnesses.
    pub id: String,
    pub name: String,
    pub description: String,
    /// Where the folder (or link) is now.
    pub path: PathBuf,
    /// Where it is when enabled (`<read dir>/<id>`).
    pub home_path: PathBuf,
    pub is_link: bool,
    pub enabled: bool,
    pub source: Source,
    /// Reason it cannot be toggled on its own (candado).
    pub lock: Option<String>,
}

/// Whether a skill can be toggled in a harness.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "reason", rename_all = "camelCase")]
pub enum Toggle {
    Allowed,
    Locked(String),
}

/// A moved skill folder, kept in the registry so it stays listed (RF-06) and
/// can be moved back.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MovedRecord {
    pub harness: String,
    pub skill: String,
    pub from: PathBuf,
    pub to: PathBuf,
}

/// One reversible effect on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    /// A folder or link moved from `from` to `to`.
    #[serde(rename_all = "camelCase")]
    Moved { harness: String, skill: String, from: PathBuf, to: PathBuf },
    /// A string added to (or removed from) a JSON array.
    #[serde(rename_all = "camelCase")]
    JsonArrayEntry { harness: String, file: PathBuf, path: Vec<String>, entry: String, added: bool },
    /// A JSON value changed from `before` to `after` (`None` = key absent).
    #[serde(rename_all = "camelCase")]
    JsonValue {
        harness: String,
        file: PathBuf,
        path: Vec<String>,
        before: Option<serde_json::Value>,
        after: Option<serde_json::Value>,
    },
    /// A JSON value (e.g. an OpenCode permission rule object) added to (or
    /// removed from) the array at `path`.
    #[serde(rename_all = "camelCase")]
    JsonArrayObject { harness: String, file: PathBuf, path: Vec<String>, entry: serde_json::Value, added: bool },
    /// A Codex `[[skills.config]]` entry `path = skill_md`, `enabled = false`.
    #[serde(rename_all = "camelCase")]
    TomlSkillEntry { harness: String, file: PathBuf, skill_md: PathBuf, added: bool },
}

impl Change {
    /// What the change is about, for action labels (skill name or entry).
    pub fn subject(&self) -> String {
        match self {
            Change::Moved { skill, .. } => skill.clone(),
            Change::JsonArrayEntry { entry, .. } => entry.clone(),
            Change::JsonValue { path, .. } => path.last().cloned().unwrap_or_default(),
            Change::JsonArrayObject { entry, .. } => match entry.get("resource").and_then(|r| r.as_str()) {
                Some(r) => r.to_string(),
                None => entry.to_string(),
            },
            Change::TomlSkillEntry { skill_md, .. } => skill_md
                .parent()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    pub fn harness(&self) -> &str {
        match self {
            Change::Moved { harness, .. }
            | Change::JsonArrayEntry { harness, .. }
            | Change::JsonValue { harness, .. }
            | Change::JsonArrayObject { harness, .. }
            | Change::TomlSkillEntry { harness, .. } => harness,
        }
    }

    /// The change that undoes this one.
    pub fn inverse(&self) -> Change {
        match self.clone() {
            Change::Moved { harness, skill, from, to } => Change::Moved { harness, skill, from: to, to: from },
            Change::JsonArrayEntry { harness, file, path, entry, added } => {
                Change::JsonArrayEntry { harness, file, path, entry, added: !added }
            }
            Change::JsonValue { harness, file, path, before, after } => {
                Change::JsonValue { harness, file, path, before: after, after: before }
            }
            Change::JsonArrayObject { harness, file, path, entry, added } => {
                Change::JsonArrayObject { harness, file, path, entry, added: !added }
            }
            Change::TomlSkillEntry { harness, file, skill_md, added } => {
                Change::TomlSkillEntry { harness, file, skill_md, added: !added }
            }
        }
    }
}

/// What adapters get from the engine.
pub struct Ctx<'a> {
    pub env: &'a Env,
    /// Folders moved out of read dirs, from the registry.
    pub moved: &'a [MovedRecord],
}

impl Ctx<'_> {
    /// `~/.local/share/skills-control/config-backups` (RS-05).
    pub fn backup_dir(&self) -> PathBuf {
        self.env.data_dir.join("config-backups")
    }
}

/// Common interface of every harness (PRD §10).
pub trait Harness: Send + Sync {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    fn detect(&self) -> Detection;
    /// Every folder it reads, shared ones included (PRD §8).
    fn read_dirs(&self) -> Vec<PathBuf>;
    fn list(&self, ctx: &Ctx) -> Result<Vec<SkillState>>;
    /// True when disabling moves the folder, so every harness reading that
    /// folder loses the skill too (RF-13).
    fn disables_by_moving(&self) -> bool {
        false
    }
    fn can_toggle(&self, skill: &SkillState) -> Toggle {
        match &skill.lock {
            Some(reason) => Toggle::Locked(reason.clone()),
            None => Toggle::Allowed,
        }
    }
    fn set_enabled(&self, ctx: &Ctx, skill: &SkillState, on: bool) -> Result<Vec<Change>>;
    fn revert(&self, ctx: &Ctx, change: &Change) -> Result<()> {
        execute(ctx, &change.inverse())
    }
}

/// Performs `change` on disk. Moving never overwrites (RS-03); JSON edits
/// touch only the named entry (RS-04) and are atomic with backup (RS-05).
pub fn execute(ctx: &Ctx, change: &Change) -> Result<()> {
    match change {
        Change::Moved { from, to, .. } => fsutil::move_entry(from, to),
        Change::JsonArrayEntry { file, path, entry, added, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            fsutil::edit_file(file, Some(&ctx.backup_dir()), |text| {
                if *added {
                    jsonedit::array_add(text, &keys, entry, file)
                } else {
                    jsonedit::array_remove(text, &keys, file, |s| s == entry)
                }
            })
            .map(|_| ())
        }
        Change::JsonValue { file, path, after, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            fsutil::edit_file(file, Some(&ctx.backup_dir()), |text| match after {
                Some(v) => jsonedit::set(text, &keys, json_to_cst(v), file),
                None => jsonedit::remove(text, &keys, file),
            })
            .map(|_| ())
        }
        Change::JsonArrayObject { file, path, entry, added, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            fsutil::edit_file(file, Some(&ctx.backup_dir()), |text| {
                crate::adapters::opencode::array_object_edit(text, &keys, entry, *added, file)
            })
            .map(|_| ())
        }
        Change::TomlSkillEntry { file, skill_md, added, .. } => {
            fsutil::edit_file(file, Some(&ctx.backup_dir()), |text| {
                crate::adapters::codex::edit(ctx.env, text, skill_md, *added, file)
            })
            .map(|_| ())
        }
    }
}

pub(crate) fn json_to_cst(v: &serde_json::Value) -> jsonedit::Value {
    use jsonedit::Value as V;
    match v {
        serde_json::Value::Null => V::Null,
        serde_json::Value::Bool(b) => V::Bool(*b),
        serde_json::Value::Number(n) => V::Number(n.to_string()),
        serde_json::Value::String(s) => V::String(s.clone()),
        serde_json::Value::Array(a) => V::Array(a.iter().map(json_to_cst).collect()),
        serde_json::Value::Object(o) => V::Object(o.iter().map(|(k, v)| (k.clone(), json_to_cst(v))).collect()),
    }
}

/// True when `p` is `dir` or inside it.
pub fn is_under(p: &Path, dir: &Path) -> bool {
    p.starts_with(dir)
}

/// Error for toggling a locked skill.
pub fn locked(reason: &str) -> Error {
    Error::Message(reason.to_string())
}
