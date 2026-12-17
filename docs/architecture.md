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
    fn disables_by_moving(&self) -> bool;         // default false; MoveFolder → true (RF-13)
    fn can_toggle(&self, skill: &SkillState) -> Toggle;   // Allowed | Locked(reason); default from skill.lock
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
| `OpenCodeDeny { config }` | append `{"action":"skill","resource":"<name>","effect":"deny"}` to `permissions` of `~/.config/opencode/opencode.json` (`opencode.jsonc` when only that exists) | remove those rules, and a V1 `permission.skill.<name> = "deny"` | OpenCode |
| `CodexConfig { config }` | append `[[skills.config]]` `path = "<abs dir>/SKILL.md"`, `enabled = false` to `~/.codex/config.toml` (`toml_edit`) | remove entries of exactly that shape | Codex, `.system` built-ins included (toggleable) |
| `GeminiDisabled { settings }` | add the name to `skills.disabled` of `~/.gemini/settings.json` | remove it | Gemini |

OpenCode and Gemini disable by **name** (`SKILL.md` `name`): every same-name skill in any
of their read dirs shares one state. Pi/Gentle Shell and Codex disable by **path**. A
disable rule the app did not write (OpenCode `*`/global V1 deny, a Codex entry with extra
keys) is read as disabled; enabling it is a reported failure (the user's rule is kept).
An unknown config shape makes the harness read-only (`readOnly`, `Error::Format`).

Read dirs: OpenCode `~/.config/opencode/{skills,skill}`, `~/.claude/skills`, `~/.agents/skills`;
Trae `~/.trae/skills`, `~/.trae-cn/skills`, `~/.agents/skills` (`docs/phase0.md`).

`Change` is serialisable and self-describing so undo works after a restart:

```rust
enum Change {
    Moved { harness, skill, from: PathBuf, to: PathBuf },
    JsonArrayEntry { harness, file: PathBuf, path: Vec<String>, entry: String, added: bool, created: Created },
    JsonValue { harness, file, path: Vec<String>, before: Option<serde_json::Value>, after: Option<serde_json::Value> },
    JsonArrayObject { harness, file, path: Vec<String>, entry: serde_json::Value, added: bool, created: Created },  // OpenCode rule
    TomlSkillEntry { harness, file, skill_md: PathBuf, added: bool, created: Created },                           // Codex entry
}
struct Created {                 // filled by `execute` when adding; `#[serde(default)]`, omitted when empty
    from: Option<usize>,         // path[from..] did not exist (Codex: 0 = `skills`, 1 = `skills.config`)
    file: bool,                  // the config file did not exist
    restore: Option<Restore>,    // { backup, beforeSha256, afterSha256 }: only when removal would not give the old bytes back
}
```

`execute` returns the change as done. `revert` applies the inverse edit: it removes the entry,
then the containers that add created (`from`) if they are empty, and deletes the file if the
add created it and only an empty document is left; containers that already existed (e.g. a
user's `"skills": []`) stay. When the writer reformatted the file (a one-line JSON object made
multi-line, a final newline added to TOML), `restore` points at the copy of the previous
version that the write kept in `config-backups` (never the contents: configs may hold tokens,
RS-06/RS-07), with the SHA-256 of the previous and of the written text. That copy is written
back only while the file's SHA-256 is still exactly what the add wrote and the copy still
hashes to the previous text; otherwise the entry-level inverse runs, so edits made by others
are kept (RS-04). A `before` text saved by older versions is still read and used, but never
written again. Disable + undo therefore
leaves configs byte-identical (criterion 2). Changes saved without `created` remove only the
entry. `ApplyReport.failures` lists each identical (harness, skill, error) once. Serialised with
`"kind"` as tag (`moved`, `jsonArrayEntry`, `jsonValue`, `jsonArrayObject`, `tomlSkillEntry`);
`Change::subject()` names the skill for labels and failures. Config writes refuse a read-only
file (the user's choice) and report it (RF-10).

`ClaudePlugin` lives in `adapters/plugins.rs`: plugin skills are listed by the Claude Code
harness with `lock = "Los plugins se activan enteros"`; `Engine::set_plugin` writes
`enabledPlugins["name@marketplace"]` as a `JsonValue` change.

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
Engine::with_harnesses(env: Env, harnesses: Vec<Box<dyn Harness>>) -> Result<Engine>  // tests
engine.overview(query: Option<&str>) -> Overview   // &mut self: the query is reused by later reports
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
  returned: { skill: string; harness: string }[];   // RF-15 banner; harness = label
};
type Group = { key: string; label: string; kind: "builtin"|"plugin"|"gentle-ai"|"repo"|"own";
  plugin: string | null; tick: Tick; enabled: number; total: number; rows: Row[] };
type Tick = "on" | "off" | "mixed" | "locked";
type Row = { id: string; name: string; summary: string; tick: Tick;
  activeIn: string[];          // labels, only when tick == "mixed" (RF-05)
  lockReason: string | null;   // tooltip when locked
  note: string | null;         // e.g. same name as a gentle-ai skill, different content
  otherOrigins: string[] };
type Plan = { warnings: string[] };            // RF-13: shared-folder effects (only when disabling)
type ApplyReport = { applied: number;          // (harness, skill) pairs switched / changes undone
  failures: { harness: string; skill: string; error: string }[];   // harness = label
  notice: string; overview: Overview };       // RF-10, RF-12
```

Tick rule (PRD §5): `on` → apply `on=false`; `off` and `mixed` → apply `on=true`; `locked` → nothing.
`overview` only considers checked harnesses (RF-04); a row's tick only counts the
checked harnesses that have the skill and allow toggling.

## Snapshot API (PRD §6 RF-17…RF-24)

```rust
engine.snapshots() -> Result<Vec<SnapshotInfo>>                 // newest first, only verified ones (RS-08)
engine.snapshot_create(name: Option<&str>) -> Result<SnapshotInfo>
engine.snapshot_diff(id: &str) -> Result<SnapshotDiff>
engine.snapshot_restore(id: &str, mode: RestoreMode, harnesses: &[String]) -> Result<ApplyReport>
engine.snapshot_delete(id: &str) -> Result<()>
```

```ts
type SnapshotInfo = { id: string; name: string; createdAt: string; automatic: boolean; skillCount: number };
type Item = { skill: string; harness: string };
type SnapshotDiff = { enable: Item[]; disable: Item[]; missing: Item[]; modified: Item[]; newSince: Item[] };
type RestoreMode = "ticks" | "full";
```

Storage: `~/.local/share/skills-control/snapshots/<id>.tar.zst` (0600, dir 0700), written to a
temporary name and renamed only after it has been re-read and verified. The archive holds
`manifest.json` (format version, name, date, automatic flag, every harness detected with each
skill's state and path, Claude plugins' enabled flags, SHA-256 of every stored file) and
`blobs/<sha256>` with each file once (dedup across harnesses). Symlinks are recorded as links
plus a copy of their content (RS-09). Configuration files are never stored whole (RS-07).
Restore always creates an automatic snapshot first and keeps the 5 newest automatic ones (RF-22).
