//! OpenCode (OpenCodeDeny mechanism): a V2 `permissions` rule
//! `{"action":"skill","resource":"<name>","effect":"deny"}` in
//! `~/.config/opencode/opencode.json` (or `opencode.jsonc` when that is the
//! one present). V1 `permission.skill` denies are read too (docs/phase0.md).

use crate::error::{Error, Result};
use crate::harness::json_to_cst;
use crate::{fsutil, jsonedit};
use jsonc_parser::cst::{CstArray, CstObject, CstRootNode};
use jsonc_parser::ParseOptions;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The config file actually used: `opencode.jsonc` only when it exists and
/// `opencode.json` does not.
pub fn config_file(config: &Path) -> PathBuf {
    let jsonc = config.with_extension("jsonc");
    if !fsutil::exists(config) && fsutil::exists(&jsonc) {
        jsonc
    } else {
        config.to_path_buf()
    }
}

/// The V2 rule written to disable `name`.
pub fn deny_rule(name: &str) -> Value {
    serde_json::json!({"action": "skill", "resource": name, "effect": "deny"})
}

/// Skill rules found in the config.
#[derive(Debug, Default)]
pub struct Rules {
    /// V2 `permissions` entries denying a skill by exact name.
    v2: Vec<Value>,
    /// V1 `permission.skill` as a map (`name` or `*` → action).
    v1: serde_json::Map<String, Value>,
    /// V1 `permission.skill` as one action for every skill.
    v1_all: Option<String>,
}

impl Rules {
    pub fn read(file: &Path) -> Result<Rules> {
        let text = fsutil::read_optional(file)?;
        let mut rules = Rules::default();
        match jsonedit::get(&text, &["permissions"], file)? {
            None => {}
            Some(Value::Array(items)) => {
                rules.v2 = items
                    .into_iter()
                    .filter(|r| r.get("action").and_then(Value::as_str) == Some("skill"))
                    .filter(|r| r.get("effect").and_then(Value::as_str) == Some("deny"))
                    .collect();
            }
            Some(_) => return Err(Error::format(file, "\"permissions\" no es una lista")),
        }
        match jsonedit::get(&text, &["permission"], file)? {
            None | Some(Value::String(_)) => {}
            Some(Value::Object(p)) => match p.get("skill") {
                None => {}
                Some(Value::String(s)) => rules.v1_all = Some(s.clone()),
                Some(Value::Object(m)) => rules.v1 = m.clone(),
                Some(_) => return Err(Error::format(file, "\"permission.skill\" no es un objeto")),
            },
            Some(_) => return Err(Error::format(file, "\"permission\" no es un objeto")),
        }
        Ok(rules)
    }

    /// V2 rules denying exactly `name`.
    pub fn v2_denies(&self, name: &str) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for r in &self.v2 {
            if r.get("resource").and_then(Value::as_str) == Some(name) && !out.contains(r) {
                out.push(r.clone());
            }
        }
        out
    }

    /// True when the V1 map denies `name` by its own key.
    pub fn v1_own_deny(&self, name: &str) -> bool {
        self.v1.get(name).and_then(Value::as_str) == Some("deny")
    }

    /// True when V1 denies `name` through `*` or a global value.
    pub fn v1_wildcard_deny(&self, name: &str) -> bool {
        if self.v1.contains_key(name) {
            return false;
        }
        let wild = self.v1.get("*").and_then(Value::as_str).or(self.v1_all.as_deref());
        wild == Some("deny")
    }

    pub fn denies(&self, name: &str) -> bool {
        !self.v2_denies(name).is_empty() || self.v1_own_deny(name) || self.v1_wildcard_deny(name)
    }
}

fn parse(text: &str, file: &Path) -> Result<CstRootNode> {
    let text = if text.trim().is_empty() { "{}\n" } else { text };
    let root = CstRootNode::parse(text, &ParseOptions::default()).map_err(|e| Error::format(file, e.to_string()))?;
    if root.value().is_some() && root.object_value().is_none() {
        return Err(Error::format(file, "la raíz no es un objeto"));
    }
    Ok(root)
}

/// Adds `entry` to the array at `path` (created if missing) unless an equal
/// value is there, or removes every equal value. Nothing else changes (RS-04).
pub fn array_object_edit(text: &str, path: &[&str], entry: &Value, added: bool, file: &Path) -> Result<String> {
    let root = parse(text, file)?;
    let (last, parents) = path.split_last().expect("empty path");
    if added {
        let mut obj = root.object_value_or_set();
        for key in parents {
            obj = child_object(&obj, key, file)?;
        }
        let arr = match obj.get(last) {
            Some(prop) => prop
                .value()
                .and_then(|v| v.as_array())
                .ok_or_else(|| Error::format(file, format!("\"{last}\" no es una lista")))?,
            None => obj.array_value_or_set(last),
        };
        if !contains(&arr, entry) {
            arr.append(json_to_cst(entry));
        }
        return Ok(root.to_string());
    }
    let Some(mut obj) = root.object_value() else { return Ok(text.to_string()) };
    for key in parents {
        match obj.get(key).and_then(|p| p.value()).and_then(|v| v.as_object()) {
            Some(o) => obj = o,
            None => return Ok(text.to_string()),
        }
    }
    let Some(arr) = obj.get(last).and_then(|p| p.value()).and_then(|v| v.as_array()) else {
        return Ok(text.to_string());
    };
    if !contains(&arr, entry) {
        return Ok(text.to_string());
    }
    for e in arr.elements() {
        if e.to_serde_value().as_ref() == Some(entry) {
            e.remove();
        }
    }
    Ok(root.to_string())
}

fn child_object(obj: &CstObject, key: &str, file: &Path) -> Result<CstObject> {
    match obj.get(key) {
        Some(prop) => prop
            .value()
            .and_then(|v| v.as_object())
            .ok_or_else(|| Error::format(file, format!("\"{key}\" no es un objeto"))),
        None => Ok(obj.object_value_or_set(key)),
    }
}

fn contains(arr: &CstArray, entry: &Value) -> bool {
    arr.elements().iter().any(|e| e.to_serde_value().as_ref() == Some(entry))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_rule_object_once_and_removes_it() {
        let f = Path::new("opencode.json");
        let src = "{\n  // c\n  \"permissions\": [\n    {\"action\": \"bash\", \"resource\": \"*\", \"effect\": \"allow\"}\n  ]\n}\n";
        let rule = deny_rule("x");
        let out = array_object_edit(src, &["permissions"], &rule, true, f).unwrap();
        assert_eq!(array_object_edit(&out, &["permissions"], &rule, true, f).unwrap(), out);
        assert!(out.contains("// c") && out.contains("\"bash\""), "{out}");
        assert_eq!(array_object_edit(&out, &["permissions"], &rule, false, f).unwrap(), src);
        assert_eq!(array_object_edit("", &["permissions"], &rule, false, f).unwrap(), "");
        assert!(matches!(array_object_edit("{\"permissions\": 1}", &["permissions"], &rule, true, f), Err(Error::Format { .. })));
        let rules = Rules::read(Path::new("/nonexistent/skills-control-none.json")).unwrap();
        assert!(!rules.denies("x"));
    }
}
