//! Where things live: the (possibly fake) home directory, the app's own data
//! and state folders, and how to find programs on the PATH.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Environment the core works against. Tests and the sandbox mode build one
/// around a fake home, so nothing outside it is ever touched.
#[derive(Debug, Clone)]
pub struct Env {
    pub home: PathBuf,
    /// `~/.local/share/skills-control`: moved skills and snapshots.
    pub data_dir: PathBuf,
    /// `~/.local/state/skills-control`: `state.json`.
    pub state_dir: PathBuf,
    /// Search path for harness programs.
    pub path: Option<OsString>,
}

impl Env {
    /// Environment around `home`, using the process `PATH`.
    pub fn for_home(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        Env {
            data_dir: home.join(".local/share/skills-control"),
            state_dir: home.join(".local/state/skills-control"),
            path: std::env::var_os("PATH"),
            home,
        }
    }

    /// Real environment. `SKILLS_CONTROL_HOME` replaces the home directory
    /// (sandbox mode); otherwise `HOME` is used.
    pub fn from_system() -> Self {
        let home = std::env::var_os("SKILLS_CONTROL_HOME")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        Env::for_home(home)
    }

    /// True when running against a home other than the user's real one.
    pub fn is_sandbox() -> bool {
        std::env::var_os("SKILLS_CONTROL_HOME").is_some()
    }

    /// `~/a/b` → `<home>/a/b`; other paths unchanged.
    pub fn expand(&self, p: &str) -> PathBuf {
        if p == "~" {
            self.home.clone()
        } else if let Some(rest) = p.strip_prefix("~/") {
            self.home.join(rest)
        } else {
            PathBuf::from(p)
        }
    }

    /// `<home>/a/b` → `~/a/b`; other paths unchanged.
    pub fn tilde(&self, p: &Path) -> String {
        match p.strip_prefix(&self.home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => p.display().to_string(),
        }
    }

    /// First executable named `program` on the search path, then in the
    /// per-user install folders a desktop-launched app does not get in its
    /// PATH (they are added by `.bashrc`): nvm (newest Node first), opencode,
    /// bun, pnpm, volta, npm-global, ~/.local/bin, cargo and linuxbrew.
    pub fn which(&self, program: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let from_path = self.path.iter().flat_map(std::env::split_paths);
        from_path.chain(self.user_bin_dirs()).map(|dir| dir.join(program)).find(|candidate| {
            std::fs::metadata(candidate)
                .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        })
    }

    fn user_bin_dirs(&self) -> Vec<PathBuf> {
        let h = &self.home;
        let mut nvm: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(h.join(".nvm/versions/node"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let version = name.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect();
                (version, e.path().join("bin"))
            })
            .collect();
        nvm.sort_by(|a, b| b.0.cmp(&a.0));
        let mut dirs: Vec<PathBuf> = nvm.into_iter().map(|(_, d)| d).collect();
        for rel in [".opencode/bin", ".bun/bin", ".local/share/pnpm", ".volta/bin", ".npm-global/bin", ".local/bin", ".cargo/bin"] {
            dirs.push(h.join(rel));
        }
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
        dirs
    }

    pub fn disabled_dir(&self) -> PathBuf {
        self.data_dir.join("disabled")
    }

    pub fn snapshots_dir(&self) -> PathBuf {
        self.data_dir.join("snapshots")
    }

    pub fn state_file(&self) -> PathBuf {
        self.state_dir.join("state.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_and_tilde_round_trip() {
        let env = Env::for_home("/h");
        assert_eq!(env.expand("~/.claude/skills"), PathBuf::from("/h/.claude/skills"));
        assert_eq!(env.expand("/abs"), PathBuf::from("/abs"));
        assert_eq!(env.tilde(Path::new("/h/.claude/skills")), "~/.claude/skills");
        assert_eq!(env.tilde(Path::new("/other")), "/other");
    }

    fn exe(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Apps opened from the desktop menu do not get the PATH that `.bashrc`
    /// builds (nvm, opencode…): programs installed there must still be found.
    #[test]
    fn which_finds_per_user_installs_outside_path() {
        let t = tempfile::tempdir().unwrap();
        let mut env = Env::for_home(t.path());
        env.path = Some(t.path().join("empty-bin").into_os_string());
        exe(&t.path().join(".nvm/versions/node/v22.0.0/bin/codex"));
        exe(&t.path().join(".opencode/bin/opencode"));
        assert_eq!(env.which("codex"), Some(t.path().join(".nvm/versions/node/v22.0.0/bin/codex")));
        assert_eq!(env.which("opencode"), Some(t.path().join(".opencode/bin/opencode")));
        assert_eq!(env.which("missing"), None);
    }

    #[test]
    fn path_wins_over_per_user_dirs_and_newest_nvm_first() {
        let t = tempfile::tempdir().unwrap();
        let mut env = Env::for_home(t.path());
        exe(&t.path().join("bin/codex"));
        exe(&t.path().join(".nvm/versions/node/v9.0.0/bin/gemini"));
        exe(&t.path().join(".nvm/versions/node/v22.1.0/bin/gemini"));
        env.path = Some(t.path().join("bin").into_os_string());
        exe(&t.path().join(".nvm/versions/node/v22.0.0/bin/codex"));
        assert_eq!(env.which("codex"), Some(t.path().join("bin/codex")));
        assert_eq!(env.which("gemini"), Some(t.path().join(".nvm/versions/node/v22.1.0/bin/gemini")));
    }
}
