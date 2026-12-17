//! Codex (CodexConfig mechanism): `[[skills.config]]` entries in
//! `~/.codex/config.toml` with `path = "<abs>/SKILL.md"` and
//! `enabled = false` (docs/phase0.md: `path` must name the `SKILL.md`).
//! Edited with `toml_edit`, so comments, order and foreign keys stay.

use crate::env::Env;
use crate::error::{Error, Result};
use crate::fsutil;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, TableLike, Value};

/// One `skills.config` entry.
struct Entry {
    /// `path`, `~/` expanded.
    path: PathBuf,
    enabled: Option<bool>,
    /// Only `path` and `enabled = false`: the shape this app writes.
    ours: bool,
}

fn entry_of(env: &Env, t: &dyn TableLike) -> Option<Entry> {
    let path = env.expand(t.get("path")?.as_str()?);
    let enabled = t.get("enabled").and_then(|v| v.as_bool());
    let ours = enabled == Some(false) && t.len() == 2;
    Some(Entry { path, enabled, ours })
}

fn parse(text: &str, file: &Path) -> Result<DocumentMut> {
    text.parse::<DocumentMut>().map_err(|e| Error::format(file, e.message().to_string()))
}

fn entries(env: &Env, doc: &DocumentMut, file: &Path) -> Result<Vec<Entry>> {
    let Some(skills) = doc.get("skills") else { return Ok(Vec::new()) };
    let skills = skills.as_table_like().ok_or_else(|| Error::format(file, "\"skills\" no es una tabla"))?;
    let mut out = Vec::new();
    match skills.get("config") {
        None => {}
        Some(Item::ArrayOfTables(aot)) => out.extend(aot.iter().filter_map(|t| entry_of(env, t))),
        Some(Item::Value(Value::Array(arr))) => {
            for v in arr.iter() {
                let t = v.as_inline_table().ok_or_else(|| Error::format(file, "\"skills.config\" no es una lista de tablas"))?;
                out.extend(entry_of(env, t));
            }
        }
        Some(_) => return Err(Error::format(file, "\"skills.config\" no es una lista de tablas")),
    }
    Ok(out)
}

/// Skill folders disabled in `file` (entries whose `path` is a `SKILL.md`).
pub fn disabled(env: &Env, file: &Path) -> Result<HashSet<PathBuf>> {
    let doc = parse(&fsutil::read_optional(file)?, file)?;
    Ok(entries(env, &doc, file)?
        .into_iter()
        .filter(|e| e.enabled == Some(false) && e.path.file_name().is_some_and(|n| n == "SKILL.md"))
        .filter_map(|e| e.path.parent().map(Path::to_path_buf))
        .collect())
}

/// True when `file` has an entry with our shape for `skill_md`.
pub fn has_own_entry(env: &Env, file: &Path, skill_md: &Path) -> Result<bool> {
    let doc = parse(&fsutil::read_optional(file)?, file)?;
    Ok(entries(env, &doc, file)?.iter().any(|e| e.ours && e.path == skill_md))
}

/// Adds our entry for `skill_md` (unless present) or removes every entry
/// with our shape for it. Other entries and keys are untouched (RS-04).
pub fn edit(env: &Env, text: &str, skill_md: &Path, added: bool, file: &Path) -> Result<String> {
    let mut doc = parse(text, file)?;
    let present = entries(env, &doc, file)?.iter().any(|e| e.ours && e.path == skill_md);
    if added == present {
        return Ok(text.to_string());
    }
    let md = skill_md.to_string_lossy().into_owned();
    if added {
        if doc.get("skills").is_none() {
            let mut t = Table::new();
            t.set_implicit(true);
            doc.insert("skills", Item::Table(t));
        }
        let skills = doc["skills"].as_table_like_mut().expect("checked by entries");
        match skills.get_mut("config") {
            Some(Item::ArrayOfTables(aot)) => aot.push(table(&md)),
            Some(Item::Value(Value::Array(arr))) => arr.push(inline(&md)),
            _ => {
                if skills.is_dotted() || doc["skills"].is_inline_table() {
                    let mut arr = toml_edit::Array::new();
                    arr.push(inline(&md));
                    doc["skills"].as_table_like_mut().expect("table").insert("config", Item::Value(Value::Array(arr)));
                } else {
                    let mut aot = ArrayOfTables::new();
                    aot.push(table(&md));
                    doc["skills"].as_table_like_mut().expect("table").insert("config", Item::ArrayOfTables(aot));
                }
            }
        }
        return Ok(doc.to_string());
    }
    // Containers stay: only what an add created is removed, by `prune`.
    let ours = |t: &dyn TableLike| entry_of(env, t).is_some_and(|e| e.ours && e.path == skill_md);
    let skills = doc["skills"].as_table_like_mut().expect("checked by entries");
    match skills.get_mut("config") {
        Some(Item::ArrayOfTables(aot)) => aot.retain(|t| !ours(t)),
        Some(Item::Value(Value::Array(arr))) => arr.retain(|v| !v.as_inline_table().is_some_and(|t| ours(t))),
        _ => {}
    }
    Ok(doc.to_string())
}

/// Which of `skills` (0) or `skills.config` (1) is missing (`None` = both there).
pub fn missing_from(text: &str, file: &Path) -> Result<Option<usize>> {
    let doc = parse(text, file)?;
    Ok(match doc.get("skills").and_then(Item::as_table_like) {
        None => Some(0),
        Some(s) if s.get("config").is_none() => Some(1),
        Some(_) => None,
    })
}

/// Removes `skills.config` (when `from <= 1`) and then `skills` (when
/// `from == 0`) if they are empty: the containers an add created.
pub fn prune(text: &str, from: usize, file: &Path) -> Result<String> {
    let mut doc = parse(text, file)?;
    let Some(skills) = doc.get_mut("skills").and_then(Item::as_table_like_mut) else { return Ok(text.to_string()) };
    let empty = match skills.get("config") {
        Some(Item::ArrayOfTables(aot)) => aot.is_empty(),
        Some(Item::Value(Value::Array(arr))) => arr.is_empty(),
        _ => false,
    };
    if !(empty && from <= 1) {
        return Ok(text.to_string());
    }
    skills.remove("config");
    if from == 0 && skills.is_empty() {
        doc.remove("skills");
    }
    Ok(doc.to_string())
}

fn table(md: &str) -> Table {
    let mut t = Table::new();
    t.insert("path", toml_edit::value(md));
    t.insert("enabled", toml_edit::value(false));
    t
}

fn inline(md: &str) -> Value {
    let mut t = InlineTable::new();
    t.insert("path", md.into());
    t.insert("enabled", false.into());
    Value::InlineTable(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_array_of_tables_and_removes_only_ours() {
        let env = Env::for_home("/h");
        let f = Path::new("config.toml");
        let md = Path::new("/h/.codex/skills/a/SKILL.md");
        let src = "# c\nmodel = \"o3\"\n";
        let out = edit(&env, src, md, true, f).unwrap();
        assert_eq!(out, "# c\nmodel = \"o3\"\n\n[[skills.config]]\npath = \"/h/.codex/skills/a/SKILL.md\"\nenabled = false\n");
        assert_eq!(edit(&env, &out, md, true, f).unwrap(), out, "added once");
        assert_eq!(missing_from(src, f).unwrap(), Some(0));
        assert_eq!(prune(&edit(&env, &out, md, false, f).unwrap(), 0, f).unwrap(), src);
        let foreign = "[[skills.config]]\npath = \"~/.codex/skills/a/SKILL.md\"\nenabled = false\nnote = \"mine\"\n";
        assert_eq!(edit(&env, foreign, md, false, f).unwrap(), foreign, "not our shape");
        assert!(matches!(edit(&env, "skills = 3\n", md, true, f), Err(Error::Format { .. })));
    }
}
