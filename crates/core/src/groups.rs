//! Groups by origin (PRD §7): built-in > plugin > gentle-ai > repository >
//! own. A skill seen with several origins takes the highest one.

use crate::adapters::plugins::plugin_name;
use crate::env::Env;
use crate::harness::{SkillState, Source};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Skills shipped by gentle-ai.
pub const GENTLE_AI_SKILLS: &[&str] = &[
    "branch-pr",
    "chained-pr",
    "cognitive-doc-design",
    "comment-writer",
    "gentle-ai-bench",
    "go-testing",
    "hermes-ephemeral-delegation",
    "issue-creation",
    "judgment-day",
    "rdd-defect-workflow",
    "skill-creator",
    "skill-improver",
    "skill-registry",
    "systemic-issue-triage",
    "work-unit-commits",
];

/// Row note when a gentle-ai name has different content.
pub const GENTLE_AI_DIFFERS: &str = "Se llama como una skill de gentle-ai, pero su contenido es distinto";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    Builtin,
    Plugin(String),
    GentleAi,
    Repo(String),
    Own,
}

impl Origin {
    pub fn key(&self) -> String {
        match self {
            Origin::Builtin => "builtin".into(),
            Origin::Plugin(k) => format!("plugin:{k}"),
            Origin::GentleAi => "gentle-ai".into(),
            Origin::Repo(s) => format!("repo:{s}"),
            Origin::Own => "own".into(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Origin::Builtin => "De serie".into(),
            Origin::Plugin(k) => format!("{} (plugin)", plugin_name(k)),
            Origin::GentleAi => "gentle-ai".into(),
            Origin::Repo(s) => s.clone(),
            Origin::Own => "Tuyas".into(),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Origin::Builtin => "builtin",
            Origin::Plugin(_) => "plugin",
            Origin::GentleAi => "gentle-ai",
            Origin::Repo(_) => "repo",
            Origin::Own => "own",
        }
    }
}

/// Folder name → repository, from `~/.agents/.skill-lock.json` (by the
/// `skillPath` folder, not the entry key).
#[derive(Debug, Default)]
pub struct RepoIndex(HashMap<String, String>);

impl RepoIndex {
    pub fn load(env: &Env) -> RepoIndex {
        let file = env.home.join(".agents/.skill-lock.json");
        let Ok(text) = fs::read_to_string(file) else { return RepoIndex::default() };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return RepoIndex::default() };
        let mut map = HashMap::new();
        for entry in json.get("skills").and_then(|s| s.as_object()).into_iter().flat_map(|o| o.values()) {
            let (Some(path), Some(source)) = (
                entry.get("skillPath").and_then(|p| p.as_str()),
                entry.get("source").and_then(|s| s.as_str()),
            ) else {
                continue;
            };
            let p = Path::new(path);
            let folder = if p.file_name().is_some_and(|n| n == "SKILL.md") { p.parent() } else { Some(p) };
            if let Some(name) = folder.and_then(|f| f.file_name()) {
                map.insert(name.to_string_lossy().into_owned(), source.to_string());
            }
        }
        RepoIndex(map)
    }

    pub fn source(&self, folder: &str) -> Option<&str> {
        self.0.get(folder).map(String::as_str)
    }
}

/// Origin of one harness entry.
pub fn origin_of(entry: &SkillState, repos: &RepoIndex) -> Origin {
    match &entry.source {
        Source::Builtin => Origin::Builtin,
        Source::Plugin { key } => Origin::Plugin(key.clone()),
        Source::Dir if GENTLE_AI_SKILLS.contains(&entry.id.as_str()) => Origin::GentleAi,
        Source::Dir => match repos.source(&entry.id) {
            Some(s) => Origin::Repo(s.to_string()),
            None => Origin::Own,
        },
    }
}

/// Note for a gentle-ai-named skill whose `SKILL.md` differs from the
/// gentle-ai copy (`~/.codex/skills/<id>` when present, else the first copy).
pub fn gentle_ai_note(env: &Env, id: &str, entries: &[&SkillState]) -> Option<String> {
    let read = |p: &Path| fs::read(p.join("SKILL.md")).ok();
    let reference = read(&env.home.join(".codex/skills").join(id))
        .or_else(|| entries.iter().find_map(|e| read(&e.path)))?;
    entries
        .iter()
        .filter(|e| e.source == Source::Dir)
        .filter_map(|e| read(&e.path))
        .any(|c| c != reference)
        .then(|| GENTLE_AI_DIFFERS.to_string())
}
