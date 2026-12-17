mod common;
use common::*;

#[test]
fn detects_by_folder_and_program_rf01_rf02() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "A.");
    h.program("claude");
    h.skill("~/.kiro/skills", "k", "K.");
    h.program("codex"); // program only, no folder
    let mut e = h.engine();
    let o = e.overview(None);
    let get = |id: &str| o.harnesses.iter().find(|x| x.id == id);
    let claude = get("claude").unwrap();
    assert!(claude.dir_exists && claude.program.is_some());
    assert_eq!(claude.dir, "~/.claude/skills");
    let kiro = get("kiro").unwrap();
    assert!(kiro.dir_exists && kiro.program.is_none() && !kiro.checked);
    let codex = get("codex").unwrap();
    assert!(!codex.dir_exists && codex.program.is_some());
    assert!(get("gemini").is_none(), "nothing on disk → not shown");
    assert!(o.harnesses.iter().all(|x| x.dir != "~/.agents/skills"), "~/.agents/skills is never a harness");
}

#[test]
fn first_run_checks_nothing_then_remembers_rf03() {
    let h = Home::new();
    h.skill("~/.claude/skills", "a", "A.");
    let mut e = h.engine();
    let o = e.overview(None);
    assert!(o.first_run);
    assert!(o.groups.is_empty());
    assert!(o.harnesses.iter().all(|x| !x.checked));
    e.set_checked(&ids(&["claude"])).unwrap();
    let o = h.engine().overview(None);
    assert!(!o.first_run);
    assert!(o.harnesses.iter().find(|x| x.id == "claude").unwrap().checked);
}

#[test]
fn lists_each_skill_once_across_harnesses_rf04() {
    let h = Home::new();
    h.skill("~/.claude/skills", "dup", "Shared skill. More.");
    h.skill("~/.gemini/skills", "dup", "Shared skill. More.");
    h.skill("~/.agents/skills", "agent", "From agents.");
    h.skill("~/.qwen/skills", "unchecked-only", "Q.");
    let mut e = h.checked(&["claude", "gemini"]);
    let o = e.overview(None);
    assert_eq!(count_rows(&o, "dup"), 1);
    assert_eq!(row(&o, "dup").summary, "Shared skill.");
    assert_eq!(count_rows(&o, "agent"), 1, "gemini reads ~/.agents/skills");
    assert_eq!(count_rows(&o, "unchecked-only"), 0, "only checked harnesses count");
}

#[test]
fn search_filters_by_name_and_description_rf07() {
    let h = Home::new();
    h.skill("~/.claude/skills", "alpha", "Handles PDFs.");
    h.skill("~/.claude/skills", "beta", "Other.");
    let mut e = h.checked(&["claude"]);
    let o = e.overview(Some("pdf"));
    assert_eq!(count_rows(&o, "alpha"), 1);
    assert_eq!(count_rows(&o, "beta"), 0);
    let o = e.overview(Some("BETA"));
    assert_eq!(count_rows(&o, "beta"), 1);
}
