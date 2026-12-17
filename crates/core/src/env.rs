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

    /// First executable named `program` on the search path.
    pub fn which(&self, program: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        let path = self.path.as_ref()?;
        std::env::split_paths(path)
            .map(|dir| dir.join(program))
            .find(|candidate| {
                std::fs::metadata(candidate)
                    .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
            })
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
}
