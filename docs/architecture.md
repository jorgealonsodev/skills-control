# Architecture

Skills Control has three parts (PRD §10):

```
crates/core/   skills-control-core: no UI. Detection, listing, groups, state, changes, undo, snapshots.
src-tauri/     Tauri 2 shell: one command per core operation, JSON in/out.
ui/            Vanilla HTML/CSS/TypeScript, compiled with tsc to ui/dist.
```

Everything is built around an `Env` (home, data dir, state dir, PATH). Tests build
it on a temporary fake home; the app honours `SKILLS_CONTROL_HOME` for a sandbox
home (see `scripts/sandbox.sh`). Real skills are never touched by tests.

## Core modules

| Module | Role |
|---|---|
| `env` | Paths: `~/.local/share/skills-control/{disabled,snapshots}`, `~/.local/state/skills-control/state.json`, `which()` |
| `error` | User-facing errors (Spanish); never contain config contents (RS-06) |
| `skill` | Scan a skills folder, parse `SKILL.md` front matter, first sentence |
| `fsutil` | `move_entry` (links stay links, never overwrite), `atomic_write` (keeps mode, backup), `edit_file` (re-read if changed) |
| `jsonedit` | Comment/order preserving JSON(C) edits on our own keys only |
| `harness` | `Harness` trait, `Detection`, `SkillState`, `Toggle`, `Change` |
| `adapters/*` | One module per harness / mechanism |
| `groups` | Origin grouping (PRD §7) |
| `registry` | `state.json`: checked harnesses, user-disabled skills, moved folders, last action |
| `engine` | Aggregates harnesses into the view, applies toggles, undo, returned skills |
| `snapshot` | `.tar.zst` snapshots with SHA-256 manifest |

## The `Harness` trait

```rust
pub trait Harness: Send + Sync {
    fn id(&self) -> &str;                         // "claude", "gentle-shell", ...
    fn label(&self) -> &str;                      // "Claude Code"
    fn detect(&self) -> Detection;                // dir exists? program on PATH?
    fn read_dirs(&self) -> Vec<PathBuf>;          // every folder it reads (shared ones too)
    fn list(&self, ctx: &Ctx) -> Result<Vec<SkillState>>;
    fn can_toggle(&self, skill: &SkillState) -> Toggle;   // Allowed | Locked(reason)
    fn set_enabled(&self, ctx: &Ctx, skill: &SkillState, on: bool) -> Result<Vec<Change>>;
    fn revert(&self, ctx: &Ctx, change: &Change) -> Result<()>;
}
```

`Ctx` gives adapters the `Env` and the registry's moved-folder records.

### Mechanisms

Adapters are mostly one generic struct configured by a mechanism:

| Mechanism | Disable | Enable | Harnesses |
|---|---|---|---|
| `PiExclusion { settings }` | add `"-~/<path>"` to `skills` array | remove matching `-` entries | Gentle Shell, Pi |
| `MoveFolder` | move folder/link to `disabled/<harness>/<skill>` | move it back (conflict → ask, RS-03) | Claude Code and every harness without a verified mechanism |
| `ClaudePlugin` | `enabledPlugins["p@m"] = false` | `= true` | Claude Code plugins (whole plugin only) |
| `OpenCodeDeny`, `CodexConfig`, `GeminiDisabled` | per Phase 0 (`docs/phase0.md`) | | |

`Change` is serialisable and self-describing so undo works after a restart:

```rust
enum Change {
    Moved { harness, skill, from: PathBuf, to: PathBuf },
    JsonArrayEntry { harness, file: PathBuf, path: Vec<String>, entry: String, added: bool },
    JsonValue { harness, file, path: Vec<String>, before: Option<serde_json::Value>, after: Option<serde_json::Value> },
    TomlSkillEntry { harness, file, skill_md: PathBuf, added: bool },
}
```

`revert` applies the inverse edit (never restores a whole file, RS-04).

### Shared folders

State is computed from **all** folders a harness reads (PRD §8). A harness "has" a
skill when it is in one of its read dirs, or when the registry records that its folder
was moved from one of its read dirs (so moved skills stay listed as disabled, RF-06).
Moving a folder therefore disables the skill for every harness that reads that folder;
`Engine::plan` reports those other harnesses so the UI can warn first (RF-13).

## Engine API (used by `src-tauri`)

All types are `Serialize` (camelCase) and are the JSON contract of the UI.

```rust
Engine::new(env: Env) -> Result<Engine>
engine.overview(query: Option<&str>) -> Overview
engine.set_checked(ids: &[String]) -> Result<Overview>
engine.plan(skills: &[String], on: bool) -> Plan
engine.apply(skills: &[String], on: bool) -> ApplyReport
engine.set_plugin(plugin: &str, on: bool) -> ApplyReport
engine.undo() -> ApplyReport
engine.disable_returned() -> ApplyReport
engine.dismiss_returned() -> Result<()>
```

```ts
type Overview = {
  sandbox: boolean; firstRun: boolean; canUndo: boolean; undoLabel: string | null;
  harnesses: { id: string; label: string; dir: string; dirExists: boolean;
               program: string | null; checked: boolean; readOnly: string | null }[];
  groups: Group[];
  returned: { skill: string; harness: string }[];   // RF-15 banner
};
type Group = { key: string; label: string; kind: "builtin"|"plugin"|"gentle-ai"|"repo"|"own";
  plugin: string | null; tick: Tick; enabled: number; total: number; rows: Row[] };
type Tick = "on" | "off" | "mixed" | "locked";
type Row = { id: string; name: string; summary: string; tick: Tick;
  activeIn: string[];          // labels, only when tick == "mixed" (RF-05)
  lockReason: string | null;   // tooltip when locked
  note: string | null;         // e.g. same name as a gentle-ai skill, different content
  otherOrigins: string[] };
type Plan = { warnings: string[] };            // RF-13: shared-folder effects
type ApplyReport = { applied: number; failures: { harness: string; skill: string; error: string }[];
  notice: string; overview: Overview };       // RF-10, RF-12
```

Tick rule (PRD §5): `on` → apply `on=false`; `off` and `mixed` → apply `on=true`; `locked` → nothing.
`overview` only considers checked harnesses (RF-04); a row's tick only counts the
checked harnesses that have the skill and allow toggling.
