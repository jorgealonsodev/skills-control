//! Harness adapters. Most harnesses are one generic [`Adapter`] configured
//! by a [`Mechanism`]; the catalogue lists every harness of PRD §8.

pub mod codex;
pub mod gemini;
pub mod opencode;
pub mod plugins;

use crate::env::Env;
use crate::error::Result;
use crate::harness::{execute, locked, Change, Created, Ctx, Detection, Harness, SkillState, Source};
use crate::skill::{read_skill, scan_dir, SkillDir};
use crate::{fsutil, jsonedit};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Reason shown on Claude Code plugin skills (PRD §8 "Skills de plugins").
pub const PLUGIN_LOCK: &str = "Los plugins se activan enteros";

/// How a harness disables a skill that lives in one of its read dirs.
/// Native mechanisms are the ones verified in Phase 0 (`docs/phase0.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mechanism {
    /// `"-~/<path>"` entries in the `skills` array of a Pi `settings.json`.
    PiExclusion { settings: PathBuf },
    /// V2 `permissions` deny rule by skill name in OpenCode's
    /// `opencode.json` (or `opencode.jsonc`); V1 `permission.skill` is read.
    OpenCodeDeny { config: PathBuf },
    /// `[[skills.config]] path = "<dir>/SKILL.md"`, `enabled = false` in
    /// Codex's `config.toml`.
    CodexConfig { config: PathBuf },
    /// Skill name in `skills.disabled` of Gemini's `settings.json`.
    GeminiDisabled { settings: PathBuf },
    /// Move the folder (or link) to `disabled/<harness>/<skill>` and back.
    MoveFolder,
}

/// Skills shipped inside the harness itself: locked with `lock`, or
/// toggled with the harness mechanism when `lock` is `None` (Codex `.system`).
#[derive(Debug, Clone)]
pub struct Builtins {
    pub dir: PathBuf,
    pub lock: Option<String>,
}

/// What the harness configuration currently disables.
enum Off {
    Nothing,
    /// Skill folders (Pi exclusions, Codex entries).
    Paths(HashSet<PathBuf>),
    /// Skill names (Gemini).
    Names(HashSet<String>),
    OpenCode(opencode::Rules),
}

impl Off {
    fn is_off(&self, home: &Path, name: &str) -> bool {
        match self {
            Off::Nothing => false,
            Off::Paths(p) => p.contains(home),
            Off::Names(n) => n.contains(name),
            Off::OpenCode(r) => r.denies(name),
        }
    }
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
        let off = self.off()?;
        let read_dirs = self.read_dirs();
        let mut out = Vec::new();
        for dir in &read_dirs {
            for s in scan_dir(dir) {
                let home = s.path.clone();
                let enabled = !off.is_off(&home, &s.name);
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
                let enabled = b.lock.is_some() || !off.is_off(&home, &s.name);
                out.push(self.entry(s, home, enabled, Source::Builtin, b.lock.clone()));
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
        if matches!(skill.source, Source::Plugin { .. }) {
            return Err(locked(PLUGIN_LOCK));
        }
        let moved_out = skill.path != skill.home_path;
        if moved_out {
            if !on {
                return Ok(Vec::new());
            }
            let mut changes = Vec::new();
            // Skipped when another harness already moved it back in this action.
            if fsutil::exists(&skill.path) || !fsutil::exists(&skill.home_path) {
                let change = Change::Moved {
                    harness: self.id.clone(),
                    skill: skill.id.clone(),
                    from: skill.path.clone(),
                    to: skill.home_path.clone(),
                };
                let change = execute(ctx, &change)?;
                changes.push(change);
            }
            // A native disable may also be in place for the restored folder.
            if self.mechanism != Mechanism::MoveFolder {
                changes.extend(self.set_native(ctx, skill, true)?);
            }
            return Ok(changes);
        }
        self.set_native(ctx, skill, on)
    }
}

impl Adapter {
    /// What the configuration disables now; an unknown shape is an error
    /// that leaves the harness read-only.
    fn off(&self) -> Result<Off> {
        Ok(match &self.mechanism {
            Mechanism::MoveFolder => Off::Nothing,
            Mechanism::PiExclusion { settings } => Off::Paths(self.exclusions(settings)?),
            Mechanism::CodexConfig { config } => Off::Paths(codex::disabled(&self.env, config)?),
            Mechanism::GeminiDisabled { settings } => Off::Names(gemini::disabled(settings)?),
            Mechanism::OpenCodeDeny { config } => Off::OpenCode(opencode::Rules::read(&opencode::config_file(config))?),
        })
    }

    /// Applies the mechanism to a skill that is in its read dir.
    fn set_native(&self, ctx: &Ctx, skill: &SkillState, on: bool) -> Result<Vec<Change>> {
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
                let change = execute(ctx, &change)?;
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
                    created: Created::default(),
                };
                let change = execute(ctx, &change)?;
                Ok(vec![change])
            }
            Mechanism::GeminiDisabled { settings } => {
                // By name: one entry covers every same-name skill.
                if gemini::disabled(settings)?.contains(&skill.name) != on {
                    return Ok(Vec::new());
                }
                let change = Change::JsonArrayEntry {
                    harness: self.id.clone(),
                    file: settings.clone(),
                    path: gemini::PATH.iter().map(|s| s.to_string()).collect(),
                    entry: skill.name.clone(),
                    added: !on,
                    created: Created::default(),
                };
                let change = execute(ctx, &change)?;
                Ok(vec![change])
            }
            Mechanism::CodexConfig { config } => {
                let skill_md = skill.home_path.join("SKILL.md");
                let off = codex::disabled(&self.env, config)?.contains(&skill.home_path);
                if off != on {
                    return Ok(Vec::new());
                }
                if on && !codex::has_own_entry(&self.env, config, &skill_md)? {
                    return Err(foreign_rule(config));
                }
                let change =
                    Change::TomlSkillEntry { harness: self.id.clone(), file: config.clone(), skill_md, added: !on, created: Created::default() };
                let change = execute(ctx, &change)?;
                Ok(vec![change])
            }
            Mechanism::OpenCodeDeny { config } => self.set_opencode(ctx, config, skill, on),
        }
    }

    fn set_opencode(&self, ctx: &Ctx, config: &Path, skill: &SkillState, on: bool) -> Result<Vec<Change>> {
        let file = opencode::config_file(config);
        let rules = opencode::Rules::read(&file)?;
        let name = &skill.name;
        if rules.denies(name) != on {
            return Ok(Vec::new());
        }
        let rule = |entry, added| Change::JsonArrayObject {
            harness: self.id.clone(),
            file: file.clone(),
            path: vec!["permissions".into()],
            entry,
            added,
            created: Created::default(),
        };
        if !on {
            let change = rule(opencode::deny_rule(name), true);
            let change = execute(ctx, &change)?;
            return Ok(vec![change]);
        }
        // A wildcard deny is the user's own rule: not ours to remove.
        if rules.v1_wildcard_deny(name) {
            return Err(foreign_rule(&file));
        }
        let mut changes = Vec::new();
        for entry in rules.v2_denies(name) {
            let change = rule(entry, false);
            let change = execute(ctx, &change)?;
            changes.push(change);
        }
        if rules.v1_own_deny(name) {
            let change = Change::JsonValue {
                harness: self.id.clone(),
                file: file.clone(),
                path: vec!["permission".into(), "skill".into(), name.clone()],
                before: Some(serde_json::Value::String("deny".into())),
                after: None,
            };
            let change = execute(ctx, &change)?;
            changes.push(change);
        }
        Ok(changes)
    }
}

/// The skill is disabled by a rule this app did not write.
fn foreign_rule(file: &Path) -> crate::Error {
    crate::Error::Message(format!(
        "{}: la desactiva una regla que no es de Skills Control; cámbiala a mano",
        file.display()
    ))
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
                created: Created::default(),
            };
            let change = execute(ctx, &change)?;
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
        lock: Some("Viene de serie con Gentle Shell; no se puede desactivar".into()),
    });
    let mut claude = Adapter::new(env, "claude", "Claude Code", &["claude"], &["~/.claude/skills"], &[], mv());
    claude.plugins = true;
    let codex_cfg = Mechanism::CodexConfig { config: env.expand("~/.codex/config.toml") };
    let mut codex = Adapter::new(env, "codex", "Codex", &["codex"], &["~/.codex/skills"], &[AGENTS], codex_cfg);
    // Phase 0: `.system` built-ins can be disabled like any other skill.
    codex.builtins = Some(Builtins { dir: env.expand("~/.codex/skills/.system"), lock: None });
    let opencode = Mechanism::OpenCodeDeny { config: env.expand("~/.config/opencode/opencode.json") };
    let gemini = Mechanism::GeminiDisabled { settings: env.expand("~/.gemini/settings.json") };
    let list: Vec<Adapter> = vec![
        gentle,
        Adapter::new(env, "pi", "Pi", &["pi"], &["~/.pi/agent/skills"], &[AGENTS], pi("~/.pi/agent/settings.json")),
        claude,
        Adapter::new(env, "opencode", "OpenCode", &["opencode"], &["~/.config/opencode/skills", "~/.config/opencode/skill"], &["~/.claude/skills", AGENTS], opencode),
        codex,
        Adapter::new(env, "gemini", "Gemini", &["gemini"], &["~/.gemini/skills"], &[AGENTS], gemini),
        Adapter::new(env, "qwen", "Qwen", &["qwen"], &["~/.qwen/skills"], &[AGENTS], mv()),
        Adapter::new(env, "copilot", "Copilot", &["copilot"], &["~/.copilot/skills"], &[AGENTS], mv()),
        Adapter::new(env, "kiro", "Kiro", &["kiro-cli", "kiro"], &["~/.kiro/skills"], &[], mv()),
        Adapter::new(env, "trae", "Trae", &["trae"], &["~/.trae/skills", "~/.trae-cn/skills"], &[AGENTS], mv()),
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
