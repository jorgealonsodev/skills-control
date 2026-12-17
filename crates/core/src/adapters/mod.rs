//! Harness adapters. Most harnesses are one generic [`Adapter`] configured
//! by a [`Mechanism`]; the catalogue lists every harness of PRD §8.

pub mod plugins;

use crate::env::Env;
use crate::error::Result;
use crate::harness::{execute, locked, Change, Ctx, Detection, Harness, SkillState, Source};
use crate::skill::{read_skill, scan_dir, SkillDir};
use crate::{fsutil, jsonedit};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Reason shown on Claude Code plugin skills (PRD §8 "Skills de plugins").
pub const PLUGIN_LOCK: &str = "Los plugins se activan enteros";

/// How a harness disables a skill that lives in one of its read dirs.
/// New native mechanisms (Phase 0: OpenCode, Codex, Gemini) are added here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mechanism {
    /// `"-~/<path>"` entries in the `skills` array of a Pi `settings.json`.
    PiExclusion { settings: PathBuf },
    /// Move the folder (or link) to `disabled/<harness>/<skill>` and back.
    MoveFolder,
}

/// Skills shipped inside the harness itself, shown locked.
#[derive(Debug, Clone)]
pub struct Builtins {
    pub dir: PathBuf,
    pub reason: String,
}

/// A harness described by its folders, programs and mechanism.
pub struct Adapter {
    pub id: String,
    pub label: String,
    pub programs: Vec<String>,
    /// Its own skills folders; the first existing one is the "dir" shown.
    pub own_dirs: Vec<PathBuf>,
    /// Folders it also reads (`~/.agents/skills`, `~/.claude/skills`).
    pub shared_dirs: Vec<PathBuf>,
    pub mechanism: Mechanism,
    pub builtins: Option<Builtins>,
    /// Claude Code plugin skills (ClaudePlugin mechanism, whole plugin only).
    pub plugins: bool,
    env: Env,
}

impl Adapter {
    pub fn new(env: &Env, id: &str, label: &str, programs: &[&str], own: &[&str], shared: &[&str], mechanism: Mechanism) -> Self {
        Adapter {
            id: id.into(),
            label: label.into(),
            programs: programs.iter().map(|p| p.to_string()).collect(),
            own_dirs: own.iter().map(|d| env.expand(d)).collect(),
            shared_dirs: shared.iter().map(|d| env.expand(d)).collect(),
            mechanism,
            builtins: None,
            plugins: false,
            env: env.clone(),
        }
    }

    fn exclusions(&self, settings: &Path) -> Result<HashSet<PathBuf>> {
        let text = fsutil::read_optional(settings)?;
        let value = jsonedit::get(&text, &["skills"], settings)?;
        let mut out = HashSet::new();
        match value {
            None => {}
            Some(serde_json::Value::Array(items)) => {
                for item in items {
                    if let Some(p) = item.as_str().and_then(|s| s.strip_prefix('-')) {
                        let p = self.env.expand(p);
                        out.insert(p.strip_suffix_skill_md());
                    }
                }
            }
            Some(_) => return Err(crate::Error::format(settings, "\"skills\" no es una lista")),
        }
        Ok(out)
    }

    fn entry(&self, s: SkillDir, home_path: PathBuf, enabled: bool, source: Source, lock: Option<String>) -> SkillState {
        SkillState {
            harness: self.id.clone(),
            id: s.id,
            name: s.name,
            description: s.description,
            path: s.path,
            home_path,
            is_link: s.is_link,
            enabled,
            source,
            lock,
        }
    }

    fn exclusion_entry(&self, home_path: &Path) -> String {
        format!("-{}", self.env.tilde(home_path))
    }
}

trait StripSkillMd {
    fn strip_suffix_skill_md(self) -> PathBuf;
}

impl StripSkillMd for PathBuf {
    fn strip_suffix_skill_md(self) -> PathBuf {
        if self.file_name().is_some_and(|n| n == "SKILL.md") {
            self.parent().map(Path::to_path_buf).unwrap_or(self)
        } else {
            self
        }
    }
}

impl Harness for Adapter {
    fn id(&self) -> &str {
        &self.id
    }

    fn label(&self) -> &str {
        &self.label
    }

    fn detect(&self) -> Detection {
        let dir = self.own_dirs.iter().find(|d| d.is_dir()).unwrap_or(&self.own_dirs[0]).clone();
        Detection {
            dir_exists: self.own_dirs.iter().any(|d| d.is_dir()),
            dir,
            program: self.programs.iter().find_map(|p| self.env.which(p)),
        }
    }

    fn read_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.own_dirs.clone();
        for d in &self.shared_dirs {
            if !dirs.contains(d) {
                dirs.push(d.clone());
            }
        }
        dirs
    }

    fn disables_by_moving(&self) -> bool {
        self.mechanism == Mechanism::MoveFolder
    }

    fn list(&self, ctx: &Ctx) -> Result<Vec<SkillState>> {
        let excluded = match &self.mechanism {
            Mechanism::PiExclusion { settings } => self.exclusions(settings)?,
            Mechanism::MoveFolder => HashSet::new(),
        };
        let read_dirs = self.read_dirs();
        let mut out = Vec::new();
        for dir in &read_dirs {
            for s in scan_dir(dir) {
                let home = s.path.clone();
                let enabled = !excluded.contains(&home);
                out.push(self.entry(s, home, enabled, Source::Dir, None));
            }
        }
        // Folders moved out of a read dir stay listed as disabled (RF-06).
        for m in ctx.moved {
            let from_read_dir = m.from.parent().is_some_and(|p| read_dirs.iter().any(|d| d == p));
            if !from_read_dir || !fsutil::exists(&m.to) {
                continue;
            }
            let s = read_skill(&m.to, m.skill.clone()).unwrap_or_else(|| SkillDir {
                id: m.skill.clone(),
                name: m.skill.clone(),
                description: String::new(),
                path: m.to.clone(),
                is_link: fs::symlink_metadata(&m.to).is_ok_and(|md| md.file_type().is_symlink()),
            });
            out.push(self.entry(s, m.from.clone(), false, Source::Dir, None));
        }
        if let Some(b) = &self.builtins {
            for s in scan_dir(&b.dir) {
                let home = s.path.clone();
                out.push(self.entry(s, home, true, Source::Builtin, Some(b.reason.clone())));
            }
        }
        if self.plugins {
            for p in plugins::plugins(&self.env)? {
                for s in p.skills {
                    let home = s.path.clone();
                    let source = Source::Plugin { key: p.key.clone() };
                    out.push(self.entry(s, home, p.enabled, source, Some(PLUGIN_LOCK.into())));
                }
            }
        }
        Ok(out)
    }

    fn set_enabled(&self, ctx: &Ctx, skill: &SkillState, on: bool) -> Result<Vec<Change>> {
        if let Some(reason) = &skill.lock {
            return Err(locked(reason));
        }
        if skill.source != Source::Dir {
            return Err(locked(PLUGIN_LOCK));
        }
        let moved_out = skill.path != skill.home_path;
        if moved_out {
            if !on {
                return Ok(Vec::new());
            }
            // Already moved back by another harness in this action.
            if !fsutil::exists(&skill.path) && fsutil::exists(&skill.home_path) {
                return Ok(Vec::new());
            }
            let change = Change::Moved {
                harness: self.id.clone(),
                skill: skill.id.clone(),
                from: skill.path.clone(),
                to: skill.home_path.clone(),
            };
            execute(ctx, &change)?;
            let mut changes = vec![change];
            // A Pi exclusion may also be in place for the restored folder.
            if let Mechanism::PiExclusion { .. } = self.mechanism {
                changes.extend(self.remove_exclusions(ctx, skill)?);
            }
            return Ok(changes);
        }
        match &self.mechanism {
            Mechanism::MoveFolder => {
                if on {
                    return Ok(Vec::new());
                }
                // Moved already by another harness reading the same folder.
                if !fsutil::exists(&skill.path) {
                    return Ok(Vec::new());
                }
                let to = fsutil::free_path(&ctx.env.disabled_dir().join(&self.id), &skill.id);
                let change = Change::Moved {
                    harness: self.id.clone(),
                    skill: skill.id.clone(),
                    from: skill.path.clone(),
                    to,
                };
                execute(ctx, &change)?;
                Ok(vec![change])
            }
            Mechanism::PiExclusion { settings } => {
                if on {
                    return self.remove_exclusions(ctx, skill);
                }
                if self.exclusions(settings)?.contains(&skill.home_path) {
                    return Ok(Vec::new());
                }
                let change = Change::JsonArrayEntry {
                    harness: self.id.clone(),
                    file: settings.clone(),
                    path: vec!["skills".into()],
                    entry: self.exclusion_entry(&skill.home_path),
                    added: true,
                };
                execute(ctx, &change)?;
                Ok(vec![change])
            }
        }
    }
}

impl Adapter {
    /// Removes every `-` entry that excludes `skill` (any spelling).
    fn remove_exclusions(&self, ctx: &Ctx, skill: &SkillState) -> Result<Vec<Change>> {
        let Mechanism::PiExclusion { settings } = &self.mechanism else { return Ok(Vec::new()) };
        let text = fsutil::read_optional(settings)?;
        let entries: Vec<String> = match jsonedit::get(&text, &["skills"], settings)? {
            Some(serde_json::Value::Array(items)) => items
                .iter()
                .filter_map(|i| i.as_str())
                .filter(|s| {
                    s.strip_prefix('-')
                        .is_some_and(|p| self.env.expand(p).strip_suffix_skill_md() == skill.home_path)
                })
                .map(String::from)
                .collect(),
            _ => Vec::new(),
        };
        let mut seen = HashSet::new();
        let mut changes = Vec::new();
        for entry in entries.into_iter().filter(|e| seen.insert(e.clone())) {
            let change = Change::JsonArrayEntry {
                harness: self.id.clone(),
                file: settings.clone(),
                path: vec!["skills".into()],
                entry,
                added: false,
            };
            execute(ctx, &change)?;
            changes.push(change);
        }
        Ok(changes)
    }
}

/// Newest gentle-pi built-in skills folder:
/// `~/.gentle-shell/versions/<v>/node_modules/.pnpm/gentle-pi@<v>…/node_modules/gentle-pi/skills`.
pub fn gentle_builtin_dir(env: &Env) -> Option<PathBuf> {
    let versions = newest_child(&env.home.join(".gentle-shell/versions"), "")?;
    let pkg = newest_child(&versions.join("node_modules/.pnpm"), "gentle-pi@")?;
    let dir = pkg.join("node_modules/gentle-pi/skills");
    dir.is_dir().then_some(dir)
}

fn newest_child(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut best: Option<(Vec<u64>, PathBuf)> = None;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(prefix) else { continue };
        if !e.path().is_dir() {
            continue;
        }
        let key = version_key(rest);
        if best.as_ref().is_none_or(|(k, _)| key > *k) {
            best = Some((key, e.path()));
        }
    }
    best.map(|(_, p)| p)
}

/// Numbers of the leading version part (`5.4.0-1.10.0` → [5,4,0,1,10,0]),
/// stopping at the first `_` (pnpm peer suffix).
fn version_key(s: &str) -> Vec<u64> {
    s.split('_')
        .next()
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect()
}

const AGENTS: &str = "~/.agents/skills";

/// Every harness of PRD §8. `~/.agents/skills` is only ever a shared folder.
pub fn catalogue(env: &Env) -> Vec<Box<dyn Harness>> {
    let pi = |settings: &str| Mechanism::PiExclusion { settings: env.expand(settings) };
    let mv = || Mechanism::MoveFolder;
    let mut gentle = Adapter::new(env, "gentle-shell", "Gentle Shell", &["gentle-shell"], &["~/.gentle-shell/agent/skills"], &[AGENTS], pi("~/.gentle-shell/agent/settings.json"));
    gentle.builtins = gentle_builtin_dir(env).map(|dir| Builtins {
        dir,
        reason: "Viene de serie con Gentle Shell; no se puede desactivar".into(),
    });
    let mut claude = Adapter::new(env, "claude", "Claude Code", &["claude"], &["~/.claude/skills"], &[], mv());
    claude.plugins = true;
    let mut codex = Adapter::new(env, "codex", "Codex", &["codex"], &["~/.codex/skills"], &[AGENTS], mv());
    codex.builtins = Some(Builtins {
        dir: env.expand("~/.codex/skills/.system"),
        reason: "Viene de serie con Codex; no se puede desactivar".into(),
    });
    let list: Vec<Adapter> = vec![
        gentle,
        Adapter::new(env, "pi", "Pi", &["pi"], &["~/.pi/agent/skills"], &[AGENTS], pi("~/.pi/agent/settings.json")),
        claude,
        Adapter::new(env, "opencode", "OpenCode", &["opencode"], &["~/.config/opencode/skills"], &["~/.claude/skills", AGENTS], mv()),
        codex,
        Adapter::new(env, "gemini", "Gemini", &["gemini"], &["~/.gemini/skills"], &[AGENTS], mv()),
        Adapter::new(env, "qwen", "Qwen", &["qwen"], &["~/.qwen/skills"], &[AGENTS], mv()),
        Adapter::new(env, "copilot", "Copilot", &["copilot"], &["~/.copilot/skills"], &[AGENTS], mv()),
        Adapter::new(env, "kiro", "Kiro", &["kiro-cli", "kiro"], &["~/.kiro/skills"], &[], mv()),
        Adapter::new(env, "trae", "Trae", &["trae"], &["~/.trae/skills"], &[], mv()),
        Adapter::new(env, "windsurf", "Windsurf", &["windsurf"], &["~/.codeium/windsurf/skills"], &[], mv()),
        Adapter::new(env, "antigravity", "Antigravity", &["antigravity"], &["~/.gemini/antigravity/skills", "~/.gemini/antigravity-cli/skills"], &[], mv()),
    ];
    list.into_iter().map(|a| Box::new(a) as Box<dyn Harness>).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_key_orders_numerically() {
        assert!(version_key("5.10.0-1.10.0") > version_key("5.4.0-1.10.0"));
        assert!(version_key("5.4.0_@earendil+pi@9.9.9") < version_key("5.4.1_x"));
    }
}
