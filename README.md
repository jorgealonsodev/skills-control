<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-dark.svg">
    <img src="docs/assets/logo-light.svg" alt="Skills Control" width="560">
  </picture>
</p>

<p align="center">
  <b>One window to see every AI agent skill on your machine and switch it on or off, per harness.</b><br>
  Claude Code · Gentle Shell · Pi · OpenCode · Codex · Gemini CLI · Qwen · Copilot · Kiro · Trae · Windsurf · Antigravity
</p>

---

Skills pile up across harnesses: the same skill lives in several folders, each tool
disables skills its own way (or not at all), and a sync can quietly reinstall what you
turned off. **Skills Control** shows them all in one list, grouped by origin, and lets
you tick them on or off in the harnesses you choose. Nothing is ever deleted, every
change can be undone, and the whole state can be saved and restored.

## Quick start

1. **Install** the package from `dist/` (or build it, see [Build](#build)):

   ```sh
   sudo apt install "./dist/Skills Control_0.1.0_amd64.deb"
   # or run the AppImage directly
   ```

2. **Open** *Skills Control* from the menu and tick the harnesses you want to manage
   (first run: none are ticked). An **Estado inicial** backup of everything is saved
   before you can change anything.
3. **Tick or untick** a skill or a whole group. The change applies at once; press
   **Deshacer** to revert it. It takes effect in the **next session** of each harness.

> **Want to try it first without touching your real skills?** Use the sandbox:
>
> ```sh
> scripts/sandbox.sh /tmp/skills-control-sandbox
> SKILLS_CONTROL_HOME=/tmp/skills-control-sandbox skills-control
> ```
>
> The window shows a *Sandbox* badge and only reads and writes inside that folder.

## How it works

### The window

| Element | Meaning |
|---|---|
| Harness chips (top) | Where a tick applies. "programa no encontrado" = folder exists but the program is not installed |
| `[✓]` / `[ ]` | On / off in every ticked harness that has the skill |
| `[–]` | On in some, off in others; the row says where it is on |
| 🔒 | That harness cannot disable it (hover for the reason) |
| Group tick | Same rules for every skill in the group; with a search active, only the visible ones |
| Banner | Skills you disabled that a sync brought back, with **Desactivar otra vez** |
| **Copias** | Create, compare, restore (ticks only, or ticks and content) and delete backups |

Keyboard: arrows to move, **Space** to tick, **Enter** to expand, **Ctrl+F** to search,
**Ctrl+Z** to undo. Shift/Ctrl+click selects several rows.

### Groups

Each skill belongs to the first group that matches:

| Order | Group | Recognised by |
|---|---|---|
| 1 | De serie | Shipped inside the harness (e.g. `gentle-pi`, `~/.codex/skills/.system`) |
| 2 | *name* (plugin) | Part of an installed Claude Code plugin |
| 3 | gentle-ai | Name is one of the skills gentle-ai installs (a note flags same-name skills with different content) |
| 4 | *owner/repo* | Listed in `~/.agents/.skill-lock.json` |
| 5 | Tuyas | Everything else |

### How each harness disables a skill

The app uses the harness's own setting when it was verified to work
([`docs/phase0.md`](docs/phase0.md)); otherwise it moves the folder aside.

| Harness | Mechanism |
|---|---|
| Gentle Shell, Pi | `"-<path>"` entry in `skills` of `settings.json` |
| OpenCode | `permissions` deny rule in `opencode.json` |
| Codex | `[[skills.config]]` with `enabled = false` in `config.toml` |
| Gemini CLI | Name in `skills.disabled` of `settings.json` |
| Claude Code plugins | `enabledPlugins` (whole plugin only) |
| Claude Code skills, Qwen, Copilot, Kiro, Trae, Windsurf, Antigravity | Folder moved to `~/.local/share/skills-control/disabled/<harness>/<skill>` |

Some folders are read by several harnesses (e.g. OpenCode also reads `~/.claude/skills`).
When moving a folder would also hide the skill from another harness, the app warns first.

## Your data is safe

- **Never deletes a skill.** Moved folders go to `disabled/`; symlinks stay symlinks.
- **Never overwrites.** If a sync reinstalled a skill with the same name, it asks which copy to keep.
- **Touches only its own config entries.** Comments, order, other keys and file permissions are
  kept; symlinked dotfiles stay links; every write is atomic with a backup first.
- **Never shows or stores config contents** (they may hold tokens).
- **Backups are verified** (SHA-256 per file) before they are listed and again before a restore;
  a damaged one is refused and nothing changes. An automatic backup is made before every restore.
- Works **offline and without root**; sends nothing anywhere.

### Files it writes

| Path | Content |
|---|---|
| `~/.local/state/skills-control/state.json` | Ticked harnesses, skills you disabled, last action (for undo) |
| `~/.local/share/skills-control/disabled/` | Skill folders moved out of a harness |
| `~/.local/share/skills-control/snapshots/` | Backups (`.tar.zst`, user-only), including **Estado inicial** |
| `~/.local/share/skills-control/config-backups/` | Previous version of every config file it edits |

## Build

Requirements: Rust (stable), Node.js 20+, and the WebKitGTK 4.1 / GTK 3 development
packages (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`).

```sh
npm install
npm run build:ui        # compiles ui/ to ui/dist
cargo test              # core tests on a fake home; never touch your skills
npm run tauri build     # .deb and AppImage in target/release/bundle/
```

Development: `npm run tauri dev`.

On a clean checkout, `cargo build` / `cargo clippy --workspace` also work before
`npm run build:ui`: `src-tauri/build.rs` writes a placeholder `ui/dist/index.html` and
prints a warning. Only `tauri build` refuses to compile without the real UI, so the
placeholder can never end up in a package.

### Project layout

```
crates/core/   Rust core: detection, groups, mechanisms, undo, backups (no UI)
src-tauri/     Tauri 2 shell: one command per core operation
ui/            Vanilla HTML/CSS/TypeScript window
scripts/       sandbox.sh: fake home with test skills
docs/          architecture, phase 0 checks, snapshot format
```

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| A harness shows "programa no encontrado" but it is installed | Programs installed in per-user folders (nvm, `~/.opencode/bin`…) are searched too; if yours lives elsewhere, add it to the `PATH` of your desktop session |
| A change does not show in an open session | Harnesses load skills at start: open a new session |
| Codex says it cannot read a skill ("fallo del ejecutor local") | Codex's sandbox fails when the folder it starts in contains unreadable subfolders; start it from a project folder |

## Documentation

- [`PRD.md`](PRD.md): full specification (Spanish)
- [`docs/architecture.md`](docs/architecture.md): core design and the UI/core JSON contract
- [`docs/phase0.md`](docs/phase0.md): how each harness mechanism was verified
- [`docs/snapshots.md`](docs/snapshots.md): backup format and restore rules

## License

[MIT](LICENSE)
