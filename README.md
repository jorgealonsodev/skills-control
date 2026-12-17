# Skills Control

A small Linux window that lists the AI agent skills installed for each harness
(Claude Code, Gentle Shell, Pi, OpenCode, Codex, Gemini CLI, …), grouped by origin,
and turns them on or off with one tick. Every change can be undone, and the whole
state can be saved and restored from named snapshots.

The full specification is in [`PRD.md`](PRD.md) (Spanish). Design notes are in
[`docs/architecture.md`](docs/architecture.md), and the per-harness mechanism checks
are in [`docs/phase0.md`](docs/phase0.md).

## What it does

- Detects every harness whose skills folder exists, and whether its program is on the `PATH`.
- Shows each skill once, with the first sentence of its description, grouped as
  *De serie*, *Plugin: …*, *gentle-ai*, *Repositorio* or *Tuyas*.
- The harness chips at the top choose where a tick applies. A half tick (`[–]`) means the
  skill is on in some harnesses and off in others; a lock means that harness cannot disable it.
- Disabling uses the harness's own setting when it has been verified to work; otherwise
  the skill folder is moved to `~/.local/share/skills-control/disabled/<harness>/<skill>`.
  Nothing is ever deleted.
- **Deshacer** reverts the last whole action. Skills that a sync reinstalled are reported
  on start, with a button to disable them again.
- **Copias** saves snapshots (`~/.local/share/skills-control/snapshots/`) and restores either
  only the ticks or the ticks and the skill contents. The first time it opens in a home it
  saves an **Estado inicial** copy of every detected harness before anything can change; it
  is never removed automatically (only by hand, after confirming). If it cannot be made the
  app still opens and says so.

Changes take effect in the next session of each harness.

## Build

Requirements: Rust (stable), Node.js 20+, and WebKitGTK 4.1 / GTK 3 development packages
(`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`).

```sh
npm install
npm run build:ui          # compiles ui/ to ui/dist
cargo test                # core tests (fake home; never touches your skills)
npm run tauri build       # .deb and AppImage in target/release/bundle/
```

Run in development with `npm run tauri dev`.

On a clean checkout `cargo build` / `cargo clippy --workspace` also work before
`npm run build:ui`: `src-tauri/build.rs` writes a placeholder `ui/dist/index.html` when it
is missing (`ui/dist` is ignored, never committed) and prints a cargo warning. Run
`npm run build:ui` to get the real UI. Only the shipped build (`tauri build`) refuses to
compile without the real UI, so the placeholder can never end up in a `.deb` or AppImage.

## Try it safely

`scripts/sandbox.sh` creates a fake home with a group of `skills-control-test-*` skills
(shared folders, a symlinked skill, a plugin, locked built-ins). Point the app at it:

```sh
scripts/sandbox.sh /tmp/skills-control-sandbox
SKILLS_CONTROL_HOME=/tmp/skills-control-sandbox skills-control
```

In sandbox mode the window shows a *Sandbox* badge and only reads and writes inside that folder.

## Files it writes

| Path | Content |
|---|---|
| `~/.local/state/skills-control/state.json` | Checked harnesses, skills you disabled, last action (for undo) |
| `~/.local/share/skills-control/disabled/` | Skill folders moved out of a harness |
| `~/.local/share/skills-control/snapshots/` | Snapshots (`.tar.zst`, user-only permissions), including the "Estado inicial" copy made on the first launch |
| `~/.local/share/skills-control/config-backups/` | Previous version of every config file it edits |

Config files are edited in place: only the app's own entries change, comments and
other keys are kept, writes are atomic and keep the file's permissions. Their contents
(which may hold tokens) are never shown or logged.

## License

MIT
