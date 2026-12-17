//! Gemini (GeminiDisabled mechanism): skill names in `skills.disabled` of
//! `~/.gemini/settings.json`, edited directly (docs/phase0.md). By name, so
//! every same-name skill of Gemini shares one state.

use crate::error::{Error, Result};
use crate::{fsutil, jsonedit};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;

/// JSON path of the list.
pub const PATH: [&str; 2] = ["skills", "disabled"];

/// Names disabled in `settings`. An unknown shape is a format error.
pub fn disabled(settings: &Path) -> Result<HashSet<String>> {
    let text = fsutil::read_optional(settings)?;
    match jsonedit::get(&text, &["skills"], settings)? {
        None | Some(Value::Object(_)) => {}
        Some(_) => return Err(Error::format(settings, "\"skills\" no es un objeto")),
    }
    match jsonedit::get(&text, &PATH, settings)? {
        None => Ok(HashSet::new()),
        Some(Value::Array(items)) => Ok(items.iter().filter_map(|i| i.as_str().map(String::from)).collect()),
        Some(_) => Err(Error::format(settings, "\"skills.disabled\" no es una lista")),
    }
}
