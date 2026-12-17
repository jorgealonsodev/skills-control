//! Minimal edits to JSON / JSONC files that keep everything else intact:
//! key order, comments, formatting and entries we do not own (RS-04).

use crate::error::{Error, Result};
use jsonc_parser::cst::{CstInputValue, CstObject, CstRootNode};
use jsonc_parser::ParseOptions;
use std::path::Path;

pub use jsonc_parser::cst::CstInputValue as Value;

fn parse(text: &str, file: &Path) -> Result<CstRootNode> {
    let text = if text.trim().is_empty() { "{}\n" } else { text };
    let root = CstRootNode::parse(text, &ParseOptions::default())
        .map_err(|e| Error::format(file, e.to_string()))?;
    if root.value().is_some() && root.object_value().is_none() {
        return Err(Error::format(file, "la raíz no es un objeto"));
    }
    Ok(root)
}

/// Value at `path` (object keys), as plain JSON.
pub fn get(text: &str, path: &[&str], file: &Path) -> Result<Option<serde_json::Value>> {
    let root = parse(text, file)?;
    let Some(mut obj) = root.object_value() else { return Ok(None) };
    for (i, key) in path.iter().enumerate() {
        let Some(prop) = obj.get(key) else { return Ok(None) };
        let Some(value) = prop.value() else { return Ok(None) };
        if i + 1 == path.len() {
            return Ok(value.to_serde_value());
        }
        match value.as_object() {
            Some(o) => obj = o,
            None => return Ok(None),
        }
    }
    Ok(root.object_value().and_then(|o| o.to_serde_value()))
}

/// Object at `path`, creating missing objects. Fails if something that is
/// not an object is in the way (unknown format → read only).
fn object_at(root: &CstRootNode, path: &[&str], file: &Path) -> Result<CstObject> {
    let mut obj = root.object_value_or_set();
    for key in path {
        obj = match obj.get(key) {
            Some(prop) => prop
                .value()
                .and_then(|v| v.as_object())
                .ok_or_else(|| Error::format(file, format!("\"{key}\" no es un objeto")))?,
            None => obj.object_value_or_set(key),
        };
    }
    Ok(obj)
}

/// Sets `path` to `value`, creating parent objects as needed.
pub fn set(text: &str, path: &[&str], value: CstInputValue, file: &Path) -> Result<String> {
    let root = parse(text, file)?;
    let (last, parents) = path.split_last().expect("empty path");
    let obj = object_at(&root, parents, file)?;
    match obj.get(last) {
        Some(prop) => prop.set_value(value),
        None => {
            obj.append(last, value);
        }
    }
    Ok(root.to_string())
}

/// Removes the key at `path` if present. Empty parent objects are left.
pub fn remove(text: &str, path: &[&str], file: &Path) -> Result<String> {
    let root = parse(text, file)?;
    let (last, parents) = path.split_last().expect("empty path");
    let mut obj = match root.object_value() {
        Some(o) => o,
        None => return Ok(text.to_string()),
    };
    for key in parents {
        match obj.get(key).and_then(|p| p.value()).and_then(|v| v.as_object()) {
            Some(o) => obj = o,
            None => return Ok(text.to_string()),
        }
    }
    if let Some(prop) = obj.get(last) {
        prop.remove();
    }
    Ok(root.to_string())
}

/// Index of the first key of `path` that is not there (`None` = all are).
pub fn missing_from(text: &str, path: &[&str], file: &Path) -> Result<Option<usize>> {
    for i in 0..path.len() {
        if get(text, &path[..=i], file)?.is_none() {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// Removes the value at `path` and then its parents, deepest first and down
/// to `path[from]`, while each is an empty array or object. Used to undo
/// containers an add created; anything non-empty stays.
pub fn prune(text: &str, path: &[&str], from: usize, file: &Path) -> Result<String> {
    let mut out = text.to_string();
    for i in (from..path.len()).rev() {
        let empty = match get(&out, &path[..=i], file)? {
            Some(serde_json::Value::Array(a)) => a.is_empty(),
            Some(serde_json::Value::Object(o)) => o.is_empty(),
            _ => false,
        };
        if !empty {
            break;
        }
        out = remove(&out, &path[..=i], file)?;
    }
    Ok(out)
}

/// Appends string `item` to the array at `path` (created if missing), unless
/// it is already there.
pub fn array_add(text: &str, path: &[&str], item: &str, file: &Path) -> Result<String> {
    let root = parse(text, file)?;
    let (last, parents) = path.split_last().expect("empty path");
    let obj = object_at(&root, parents, file)?;
    let arr = match obj.get(last) {
        Some(prop) => prop
            .value()
            .and_then(|v| v.as_array())
            .ok_or_else(|| Error::format(file, format!("\"{last}\" no es una lista")))?,
        None => obj.array_value_or_set(last),
    };
    let present = arr.elements().iter().any(|e| {
        e.as_string_lit().and_then(|s| s.decoded_value().ok()).as_deref() == Some(item)
    });
    if !present {
        arr.append(CstInputValue::String(item.to_string()));
    }
    Ok(root.to_string())
}

/// Removes every string element of the array at `path` for which `pred`
/// holds. Other elements are untouched.
pub fn array_remove(text: &str, path: &[&str], file: &Path, pred: impl Fn(&str) -> bool) -> Result<String> {
    let root = parse(text, file)?;
    let mut obj = match root.object_value() {
        Some(o) => o,
        None => return Ok(text.to_string()),
    };
    let (last, parents) = path.split_last().expect("empty path");
    for key in parents {
        match obj.get(key).and_then(|p| p.value()).and_then(|v| v.as_object()) {
            Some(o) => obj = o,
            None => return Ok(text.to_string()),
        }
    }
    let Some(arr) = obj.get(last).and_then(|p| p.value()).and_then(|v| v.as_array()) else {
        return Ok(text.to_string());
    };
    for e in arr.elements() {
        if let Some(s) = e.as_string_lit().and_then(|s| s.decoded_value().ok()) {
            if pred(&s) {
                e.remove();
            }
        }
    }
    Ok(root.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const F: &str = "settings.json";

    #[test]
    fn edits_keep_comments_order_and_foreign_keys() {
        let src = "{\n  // keep me\n  \"token\": \"secret\",\n  \"skills\": [\"-~/a\"],\n  \"z\": 1\n}\n";
        let out = array_add(src, &["skills"], "-~/b", Path::new(F)).unwrap();
        assert!(out.contains("// keep me"));
        assert!(out.find("token").unwrap() < out.find("skills").unwrap());
        assert!(out.find("skills").unwrap() < out.find("\"z\"").unwrap());
        assert!(out.contains("\"-~/b\""));
        let back = array_remove(&out, &["skills"], Path::new(F), |s| s == "-~/b").unwrap();
        assert_eq!(back.replace([' ', '\n'], ""), src.replace([' ', '\n'], ""));
        assert!(back.contains("// keep me"));
    }

    #[test]
    fn set_creates_parents_and_remove_is_noop_when_absent() {
        let out = set("{}", &["permission", "skill", "x"], Value::String("deny".into()), Path::new(F)).unwrap();
        let v = get(&out, &["permission", "skill", "x"], Path::new(F)).unwrap();
        assert_eq!(v, Some(serde_json::json!("deny")));
        let gone = remove(&out, &["permission", "skill", "x"], Path::new(F)).unwrap();
        assert_eq!(get(&gone, &["permission", "skill", "x"], Path::new(F)).unwrap(), None);
        assert_eq!(remove("{\"a\":1}", &["b", "c"], Path::new(F)).unwrap(), "{\"a\":1}");
    }

    #[test]
    fn unknown_shape_is_a_format_error() {
        assert!(matches!(array_add("{\"skills\": 3}", &["skills"], "x", Path::new(F)), Err(Error::Format { .. })));
        assert!(matches!(set("[1]", &["a"], Value::Null, Path::new(F)), Err(Error::Format { .. })));
    }
}
