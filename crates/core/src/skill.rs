//! Reading skills from disk: folder scan and `SKILL.md` front matter.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// A skill folder found on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillDir {
    /// Folder name; the identity used across harnesses.
    pub id: String,
    /// `name:` from the front matter, or the folder name.
    pub name: String,
    /// Full `description:` from the front matter.
    pub description: String,
    /// Location of the folder (or of the symlink to it).
    pub path: PathBuf,
    /// The entry is a symbolic link.
    pub is_link: bool,
}

impl SkillDir {
    pub fn skill_md(&self) -> PathBuf {
        self.path.join("SKILL.md")
    }
}

/// Skill folders directly inside `dir`. Entries whose name starts with `.`
/// or `_` are skipped (`.system`, `_shared`), as are folders without a
/// `SKILL.md`. A missing `dir` yields an empty list.
pub fn scan_dir(dir: &Path) -> Vec<SkillDir> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<SkillDir> = entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if id.starts_with('.') || id.starts_with('_') {
                return None;
            }
            read_skill(&e.path(), id)
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Reads one skill folder; `None` when it holds no readable `SKILL.md`.
pub fn read_skill(path: &Path, id: String) -> Option<SkillDir> {
    let is_link = fs::symlink_metadata(path).ok()?.file_type().is_symlink();
    let text = fs::read_to_string(path.join("SKILL.md")).ok()?;
    let (name, description) = parse_front_matter(&text);
    Some(SkillDir {
        name: name.unwrap_or_else(|| id.clone()),
        description: description.unwrap_or_default(),
        id,
        path: path.to_path_buf(),
        is_link,
    })
}

/// Extracts `name` and `description` from YAML front matter. Handles plain,
/// quoted and folded (`>` / `|`) scalars, which is all skills use.
pub fn parse_front_matter(text: &str) -> (Option<String>, Option<String>) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, None);
    }
    let block: Vec<&str> = lines.take_while(|l| l.trim() != "---").collect();
    (field(&block, "name"), field(&block, "description"))
}

fn field(block: &[&str], key: &str) -> Option<String> {
    let prefix = format!("{key}:");
    let idx = block.iter().position(|l| l.starts_with(&prefix))?;
    let raw = block[idx][prefix.len()..].trim();
    let value = if raw.is_empty() || raw.starts_with('>') || raw.starts_with('|') {
        block[idx + 1..]
            .iter()
            .take_while(|l| l.starts_with(' ') || l.starts_with('\t') || l.trim().is_empty())
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        unquote(raw)
    };
    (!value.is_empty()).then_some(value)
}

fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    if s.len() >= 2 && (b[0] == b'"' && b[s.len() - 1] == b'"' || b[0] == b'\'' && b[s.len() - 1] == b'\'') {
        s[1..s.len() - 1].replace("\\\"", "\"").replace("''", "'")
    } else {
        s.to_string()
    }
}

/// First sentence of a description, for the list row (RF-05).
pub fn first_sentence(text: &str) -> String {
    let text = text.trim();
    let mut end = text.len();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (i, &(pos, c)) in chars.iter().enumerate() {
        if matches!(c, '.' | '!' | '?') {
            let next = chars.get(i + 1).map(|&(_, n)| n);
            if next.is_none() || next.is_some_and(char::is_whitespace) {
                end = pos + c.len_utf8();
                break;
            }
        }
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_quoted_and_folded_fields() {
        let (n, d) = parse_front_matter("---\nname: go-testing\ndescription: \"Apply Go tests. More.\"\n---\nbody");
        assert_eq!(n.as_deref(), Some("go-testing"));
        assert_eq!(d.as_deref(), Some("Apply Go tests. More."));
        let (_, d) = parse_front_matter("---\nname: x\ndescription: >\n  Line one\n  line two.\nother: 1\n---\n");
        assert_eq!(d.as_deref(), Some("Line one line two."));
        assert_eq!(parse_front_matter("no front matter"), (None, None));
    }

    #[test]
    fn first_sentence_stops_at_sentence_end_only() {
        assert_eq!(first_sentence("Next.js 15 patterns. Trigger: x"), "Next.js 15 patterns.");
        assert_eq!(first_sentence("No period here"), "No period here");
    }

    #[test]
    fn scan_skips_hidden_shared_and_folders_without_skill_md() {
        let t = tempfile::tempdir().unwrap();
        for d in ["a", ".system", "_shared", "empty"] {
            fs::create_dir(t.path().join(d)).unwrap();
        }
        for d in ["a", ".system", "_shared"] {
            fs::write(t.path().join(d).join("SKILL.md"), "---\nname: a\n---\n").unwrap();
        }
        let ids: Vec<_> = scan_dir(t.path()).into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["a"]);
        assert!(scan_dir(&t.path().join("missing")).is_empty());
    }
}
