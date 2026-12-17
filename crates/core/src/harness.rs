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

/// What an adding config edit created, so its inverse removes exactly that
/// and the file ends as it was (criterion 2). Empty for changes saved before
/// this was recorded: their inverse removes only the entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    /// `path[from..]` did not exist (key, parent objects, array or table).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
    /// The file did not exist.
    #[serde(default, skip_serializing_if = "is_false")]
    pub file: bool,
    /// Set only when removing the entry and the created containers would not
    /// give the previous bytes back (e.g. the JSON writer made a one-line
    /// object multi-line, or TOML added a final newline).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore: Option<Restore>,
}

/// Where the file before an add was backed up, written back by its inverse
/// only while the file is still exactly what the add wrote (nobody else
/// changed it, RS-04) and the backup is still that previous version. The
/// contents themselves never go to state.json: they may hold tokens (RS-06,
/// RS-07).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Restore {
    /// Previous text, as saved by older versions; read, never written again.
    #[serde(default, skip_serializing)]
    pub before: Option<String>,
    /// Copy of the previous version in `config-backups`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<PathBuf>,
    /// SHA-256 (hex) of the file right before the add.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub before_sha256: String,
    /// SHA-256 (hex) of the file right after the add.
    pub after_sha256: String,
}

impl Restore {
    /// The previous text, if the file is still what the add wrote (`now`)
    /// and the backup still holds what was there before.
    fn previous(&self, now: &str) -> Option<String> {
        if sha256(now) != self.after_sha256 {
            return None;
        }
        if let Some(before) = &self.before {
            return Some(before.clone());
        }
        let Some(backup) = &self.backup else {
            // The add created the file: "before" is no file at all (R3).
            return (self.before_sha256 == sha256("")).then(String::new);
        };
        let text = std::fs::read_to_string(backup).ok()?;
        (sha256(&text) == self.before_sha256).then_some(text)
    }

    /// Moves a `before` text saved by older versions into a private copy in
    /// `dir` (0600) and records it, so it survives later saves of
    /// state.json without ever going back into it. Kept in memory if the
    /// copy cannot be written.
    fn migrate(&mut self, dir: &Path, file: &Path) -> bool {
        let Some(before) = self.before.take() else { return false };
        let name = format!("{}.antes", file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
        let sum = sha256(&before);
        // A copy from an earlier launch whose save failed is reused, never
        // written again (one copy, not one per launch).
        let same = |p: &PathBuf| std::fs::read_to_string(p).is_ok_and(|t| sha256(&t) == sum);
        let existing = std::fs::read_dir(dir).ok().and_then(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n == name || n.strip_prefix(&format!("{name}.")).is_some_and(|k| k.parse::<u32>().is_ok())
                })
                .map(|e| e.path())
                .find(same)
        });
        let write = || -> Result<PathBuf> {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            if let Some(p) = existing.clone() {
                return Ok(p);
            }
            fsutil::create_private_dir(dir)?;
            let p = fsutil::free_path(dir, &name);
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&p)
                .map_err(|e| Error::io(&p, e))?;
            f.write_all(before.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| Error::io(&p, e))?;
            Ok(p)
        };
        match write() {
            Ok(p) => {
                self.backup = Some(p);
                self.before_sha256 = sum;
                true
            }
            Err(_) => {
                self.before = Some(before);
                false
            }
        }
    }
}

fn sha256(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Created {
    pub fn is_empty(&self) -> bool {
        *self == Created::default()
    }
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
    JsonArrayEntry {
        harness: String,
        file: PathBuf,
        path: Vec<String>,
        entry: String,
        added: bool,
        #[serde(default, skip_serializing_if = "Created::is_empty")]
        created: Created,
    },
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
    JsonArrayObject {
        harness: String,
        file: PathBuf,
        path: Vec<String>,
        entry: serde_json::Value,
        added: bool,
        #[serde(default, skip_serializing_if = "Created::is_empty")]
        created: Created,
    },
    /// A Codex `[[skills.config]]` entry `path = skill_md`, `enabled = false`.
    #[serde(rename_all = "camelCase")]
    TomlSkillEntry {
        harness: String,
        file: PathBuf,
        skill_md: PathBuf,
        added: bool,
        #[serde(default, skip_serializing_if = "Created::is_empty")]
        created: Created,
    },
    /// Only the registry: the moved-folder record `from` → `to` is kept
    /// (`added`) or forgotten. Nothing on disk changes (conflicts, RS-03).
    #[serde(rename_all = "camelCase")]
    Record { harness: String, skill: String, from: PathBuf, to: PathBuf, added: bool },
}

impl Change {
    /// What the change is about, for action labels (skill name or entry).
    pub fn subject(&self) -> String {
        match self {
            Change::Moved { skill, .. } | Change::Record { skill, .. } => skill.clone(),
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
            | Change::TomlSkillEntry { harness, .. }
            | Change::Record { harness, .. } => harness,
        }
    }

    /// For an add whose inverse was meant to give the previous bytes back from
    /// a backup: the file, when that is no longer possible (the file changed
    /// since, or the backup is gone or different). Undo then only removes the
    /// entry and says so (R4).
    pub fn inexact_restore(&self) -> Option<PathBuf> {
        let (file, created) = match self {
            Change::JsonArrayEntry { file, added: true, created, .. }
            | Change::JsonArrayObject { file, added: true, created, .. }
            | Change::TomlSkillEntry { file, added: true, created, .. } => (file, created),
            _ => return None,
        };
        let r = created.restore.as_ref()?;
        let now = fsutil::read_optional(file).ok()?;
        r.previous(&now).is_none().then(|| file.clone())
    }

    /// See [`Restore::migrate`]; `dir` is `config-backups`. True when a
    /// copy was written.
    pub fn migrate_legacy_before(&mut self, dir: &Path) -> bool {
        match self {
            Change::JsonArrayEntry { file, created, .. }
            | Change::JsonArrayObject { file, created, .. }
            | Change::TomlSkillEntry { file, created, .. } => {
                created.restore.as_mut().is_some_and(|r| r.migrate(dir, file))
            }
            _ => false,
        }
    }

    /// The change that undoes this one.
    pub fn inverse(&self) -> Change {
        match self.clone() {
            Change::Moved { harness, skill, from, to } => Change::Moved { harness, skill, from: to, to: from },
            Change::JsonArrayEntry { harness, file, path, entry, added, created } => {
                Change::JsonArrayEntry { harness, file, path, entry, added: !added, created }
            }
            Change::JsonValue { harness, file, path, before, after } => {
                Change::JsonValue { harness, file, path, before: after, after: before }
            }
            Change::JsonArrayObject { harness, file, path, entry, added, created } => {
                Change::JsonArrayObject { harness, file, path, entry, added: !added, created }
            }
            Change::TomlSkillEntry { harness, file, skill_md, added, created } => {
                Change::TomlSkillEntry { harness, file, skill_md, added: !added, created }
            }
            Change::Record { harness, skill, from, to, added } => Change::Record { harness, skill, from, to, added: !added },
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
        execute(ctx, &change.inverse()).map(|_| ())
    }
}

/// Performs `change` on disk and returns it as done: an add records in
/// `created` what did not exist before, so its inverse leaves the file as it
/// was. Moving never overwrites (RS-03); config edits touch only the named
/// entry and what that entry's add created (RS-04), atomically with backup
/// (RS-05).
pub fn execute(ctx: &Ctx, change: &Change) -> Result<Change> {
    let mut done = change.clone();
    match &mut done {
        Change::Moved { from, to, .. } => fsutil::move_entry(from, to)?,
        Change::Record { .. } => {}
        Change::JsonArrayEntry { file, path, entry, added, created, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            let file: &Path = file;
            *created = edit_config(
                ctx,
                file,
                *added,
                created,
                Format::Json(&keys),
                |text, add| {
                    if add {
                        jsonedit::array_add(text, &keys, entry, file)
                    } else {
                        jsonedit::array_remove(text, &keys, file, |s| s == entry)
                    }
                },
            )?;
        }
        Change::JsonValue { file, path, after, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            fsutil::edit_file(file, Some(&ctx.backup_dir()), |text| match after {
                Some(v) => jsonedit::set(text, &keys, json_to_cst(v), file),
                None => jsonedit::remove(text, &keys, file),
            })?;
        }
        Change::JsonArrayObject { file, path, entry, added, created, .. } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            let file: &Path = file;
            *created = edit_config(ctx, file, *added, created, Format::Json(&keys), |text, add| {
                crate::adapters::opencode::array_object_edit(text, &keys, entry, add, file)
            })?;
        }
        Change::TomlSkillEntry { file, skill_md, added, created, .. } => {
            let file: &Path = file;
            *created = edit_config(ctx, file, *added, created, Format::CodexToml, |text, add| {
                crate::adapters::codex::edit(ctx.env, text, skill_md, add, file)
            })?;
        }
    }
    Ok(done)
}

/// How to find and prune the containers of a config entry.
enum Format<'a> {
    /// JSON array at these object keys.
    Json(&'a [&'a str]),
    /// Codex `skills.config`.
    CodexToml,
}

impl Format<'_> {
    fn missing_from(&self, text: &str, file: &Path) -> Result<Option<usize>> {
        match self {
            Format::Json(keys) => jsonedit::missing_from(text, keys, file),
            Format::CodexToml => crate::adapters::codex::missing_from(text, file),
        }
    }

    fn prune(&self, text: &str, from: usize, file: &Path) -> Result<String> {
        match self {
            Format::Json(keys) => jsonedit::prune(text, keys, from, file),
            Format::CodexToml => crate::adapters::codex::prune(text, from, file),
        }
    }

    /// True when nothing but an empty document is left.
    fn blank(&self, text: &str) -> bool {
        let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
        match self {
            Format::Json(_) => compact.is_empty() || compact == "{}",
            Format::CodexToml => compact.is_empty(),
        }
    }
}

/// Edits `file` with `op(text, add)`. Adding records what was missing (and
/// the previous bytes when the plain inverse would not give them back);
/// removing also removes what that add created, now empty, and the file
/// itself when the add created it and only an empty document is left.
fn edit_config(
    ctx: &Ctx,
    file: &Path,
    added: bool,
    created: &Created,
    format: Format,
    op: impl Fn(&str, bool) -> Result<String>,
) -> Result<Created> {
    let backup = ctx.backup_dir();
    // Entry removal plus pruning of what `c` created.
    let remove = |text: &str, c: &Created| -> Result<String> {
        let out = op(text, false)?;
        match c.from {
            Some(from) if out != text => format.prune(&out, from, file),
            _ => Ok(out),
        }
    };
    if added {
        let file_missing = !fsutil::exists(file);
        let mut rec = Created::default();
        let edit = fsutil::edit_file(file, Some(&backup), |text| {
            rec = Created { from: format.missing_from(text, file)?, file: file_missing, restore: None };
            let out = op(text, true)?;
            if out != text {
                let back = remove(&out, &rec)?;
                let same = back == text || (file_missing && format.blank(&back));
                if !same {
                    rec.restore = Some(Restore {
                        before_sha256: sha256(text),
                        after_sha256: sha256(&out),
                        ..Restore::default()
                    });
                }
            }
            Ok(out)
        })?;
        // Without a backup copy there is nothing to restore from.
        rec.restore = match (rec.restore.take(), edit) {
            (Some(r), fsutil::Edit::Written { backup: Some(b) }) => Some(Restore { backup: Some(b), ..r }),
            // The file did not exist: "before" is no file, nothing to back up.
            (Some(r), fsutil::Edit::Written { backup: None }) if file_missing => Some(r),
            _ => None,
        };
        return Ok(rec);
    }
    let changed = fsutil::edit_file(file, Some(&backup), |text| {
        match created.restore.as_ref().and_then(|r| r.previous(text)) {
            Some(before) => Ok(before),
            None => remove(text, created),
        }
    })?
    .changed();
    if changed && created.file && format.blank(&fsutil::read_optional(file)?) {
        std::fs::remove_file(file).map_err(|e| Error::io(file, e))?;
    }
    Ok(created.clone())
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
