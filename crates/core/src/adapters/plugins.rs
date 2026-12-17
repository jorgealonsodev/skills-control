//! Claude Code plugins (ClaudePlugin mechanism): read from
//! `~/.claude/plugins/installed_plugins.json`, enabled through
//! `enabledPlugins["name@marketplace"]` in `~/.claude/settings.json`.
//! Plugins switch on and off as a whole (PRD §8).

use crate::env::Env;
use crate::error::{Error, Result};
use crate::harness::{execute, Change, Ctx};
use crate::skill::{scan_dir, SkillDir};
use crate::{fsutil, jsonedit};
use std::path::{Path, PathBuf};

/// Harness id that owns plugin changes.
pub const HARNESS: &str = "claude";

#[derive(Debug, Clone)]
pub struct Plugin {
    /// `name@marketplace`.
    pub key: String,
    pub name: String,
    pub enabled: bool,
    pub skills: Vec<SkillDir>,
}

pub fn settings_file(env: &Env) -> PathBuf {
    env.home.join(".claude/settings.json")
}

fn installed_file(env: &Env) -> PathBuf {
    env.home.join(".claude/plugins/installed_plugins.json")
}

/// Display name of a plugin key (`figma@market` → `figma`).
pub fn plugin_name(key: &str) -> &str {
    key.split('@').next().unwrap_or(key)
}

fn enabled_value(env: &Env, key: &str) -> Result<Option<serde_json::Value>> {
    let file = settings_file(env);
    let text = fsutil::read_optional(&file)?;
    jsonedit::get(&text, &["enabledPlugins", key], &file)
}

/// Installed plugins with their skills. A missing install list means none.
pub fn plugins(env: &Env) -> Result<Vec<Plugin>> {
    let file = installed_file(env);
    let text = fsutil::read_optional(&file)?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| Error::format(&file, e.to_string()))?;
    let Some(map) = json.get("plugins").and_then(|p| p.as_object()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (key, installs) in map {
        let mut skills: Vec<SkillDir> = Vec::new();
        for inst in installs.as_array().into_iter().flatten() {
            if let Some(path) = inst.get("installPath").and_then(|p| p.as_str()) {
                for s in scan_dir(&Path::new(path).join("skills")) {
                    if !skills.iter().any(|k| k.id == s.id) {
                        skills.push(s);
                    }
                }
            }
        }
        let enabled = enabled_value(env, key)? == Some(serde_json::Value::Bool(true));
        out.push(Plugin { name: plugin_name(key).to_string(), key: key.clone(), enabled, skills });
    }
    out.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}

/// Switches a whole plugin; returns the change, or `None` when it already
/// was in that state.
pub fn set_plugin(ctx: &Ctx, key: &str, on: bool) -> Result<Option<Change>> {
    let before = enabled_value(ctx.env, key)?;
    let after = Some(serde_json::Value::Bool(on));
    if before == after {
        return Ok(None);
    }
    let change = Change::JsonValue {
        harness: HARNESS.into(),
        file: settings_file(ctx.env),
        path: vec!["enabledPlugins".into(), key.into()],
        before,
        after,
    };
    let change = execute(ctx, &change)?;
    Ok(Some(change))
}
