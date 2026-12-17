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
| `fsutil` | `move_entry` (links stay links, never overwrite), `copy_tree` (never overwrites: an existing destination, or any file inside it, is an error, RS-03), `atomic_write` (keeps mode, backup; a symlinked config stays a link), `edit_file` (re-read if changed) |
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
    Record { harness, skill, from: PathBuf, to: PathBuf, added: bool },  // registry only: keep/forget a moved record (conflicts)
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
are kept (RS-04), and the undo `notice` says which file did not come back byte for byte (R4).
When the add created the file there is no backup: `beforeSha256` is the SHA-256 of the empty
text and the inverse leaves no file. A `before` text saved by older versions is moved, when
state.json is loaded, into a `config-backups/<file>.antes` copy (0600) recorded as `backup` +
`beforeSha256`, and state.json is saved at once: it never goes back into state.json. The
migration is best effort: if state.json cannot be written the load still succeeds with the
migrated registry in memory, `Overview.startupNotice` says the updated state could not be saved
(R4-002), and the next launch reuses the existing `.antes[.N]` copy whose
SHA-256 matches instead of writing another one.
Disable + undo therefore
leaves configs byte-identical (criterion 2). Changes saved without `created` remove only the
entry. `ApplyReport.failures` lists each identical (harness, skill, error) once. Serialised with
`"kind"` as tag (`moved`, `jsonArrayEntry`, `jsonValue`, `jsonArrayObject`, `tomlSkillEntry`);
`Change::subject()` names the skill for labels and failures. Config writes refuse a read-only
file (the user's choice) and report it (RF-10). A config that is a symlink (dotfiles, also
chained or relative) stays a link: `atomic_write` follows it and writes the real file
atomically next to it, keeping its mode, and backs up the real file.

Moving across file systems copies then removes. The copy's root is created exclusively, so an
existing destination is an error that removes nothing; a failed copy removes only what that run
created (R1-001). A failed removal after a full copy is `Error::PartialMove { from, to }`: the
message says the original may be incomplete and names the full copy; `Registry::keep_partial`
records a moved record for a full copy in `disabled/`, so it stays listed and restorable
(R4-003); a partial move out of `disabled/` (enabling, or undoing a disable) drops the record of
the incomplete original, so the app sees the full copy in the harness folder, and undo counts
that move as done (it reports the failure but does not keep it pending). In-crate tests
simulate these failures with the `#[cfg(test)]` seam `fsutil::fault` (`src/fault_tests.rs`), so
they never need a second file system. Row notes are joined with a single period (R3-005).

### Conflicts (RS-03)

A moved-out skill whose home path is taken again (a sync reinstalled it) is a **conflict**:
never overwritten, never a silent no-op. The installed copy shows the tick (`on`), so the
row carries the note `STORED_COPY_NOTE` ("Hay una copia desactivada guardada…") while a moved
record of that skill, in a folder a checked harness reads, has both paths present.

- `apply(skills, on)` (either direction) reports such a record in `ApplyReport.conflicts`
  and does not switch the skill in the harnesses that read that folder; the rest proceeds.
- A move back that hits an occupied path while applying (two stored copies) or while undoing
  is reported the same way, not as a failure; an undo keeps that change (and its toggle, A4)
  as the last action.
- `resolve_conflict(skill, harness_id, keep)`, one undoable action, the skill counted enabled:
  - `Keep::Current`: the installed one stays; the disabled copy stays on disk in `disabled/`,
    only its record is dropped (`Change::Record`), and `notice` gives its path.
  - `Keep::Disabled`: the installed one is moved to `disabled/<harness>/<skill>[.N]` (free
    name, no record), then the disabled copy is moved back; `notice` gives where the installed
    one went. Nothing is ever deleted.
  - A failing step is rolled back newest first; a rollback move that also fails keeps the
    moved record of the copy where it stayed. The failure names every place a copy now is
    (R4-001/R3-003).
  - Pending changes of the previous last action are kept before the choice, except the move
    the choice settles and that skill's toggle, so they stay undoable (R3-002) — but only when
    they are the leftovers of a failed undo (`LastAction.failedUndo`, set by `undo` when some
    change could not be reverted). A previous action that succeeded is replaced, so undoing
    the choice reverts only the choice (R4-001).

The UI shows one dialog per conflict ("Ya hay otra «X» en <harness>. ¿Cuál conservar?",
"Conservar la instalada" / "Recuperar la desactivada" / "Decidir más tarde").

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
engine.resolve_conflict(skill: &str, harness_id: &str, keep: Keep) -> ApplyReport   // Keep: "current" | "disabled"
engine.disable_returned() -> ApplyReport
engine.dismiss_returned() -> Result<()>
```

```ts
type Overview = {
  sandbox: boolean; firstRun: boolean; canUndo: boolean; undoLabel: string | null;
  startupNotice: string | null;  // e.g. the first-run "Estado inicial" copy could not be made (T10)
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
  conflicts: { skill: string; harness: string; harnessId: string;  // RS-03; harness = label
               current: string; disabled: string }[];              // "~" paths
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
type SnapshotInfo = { id: string; name: string; createdAt: string; automatic: boolean;
  initial: boolean;              // "Estado inicial": made on first run, never pruned (T10)
  skillCount: number };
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

## Build without the UI

`src-tauri/build.rs` needs `ui/dist` at compile time. When `ui/dist/index.html` is missing it
writes a placeholder and every build keeps compiling with a `cargo:warning` (`cargo test`,
`cargo clippy`, also `--release`, and `tauri dev`). Only the shipped app fails without the real
UI: `tauri build` enables tauri's `custom-protocol` feature, which tauri's build script reports
as `DEP_TAURI_DEV=false`; then a missing or placeholder `index.html` stops the build
(R3-release-clean-checkout).
