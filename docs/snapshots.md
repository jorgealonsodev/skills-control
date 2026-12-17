# Snapshots (copias)

Implements PRD §6 RF-17…RF-24 and §9 RS-07…RS-09. Code: `crates/core/src/snapshot.rs`
(API) and `snapshot/{archive,capture,plan}.rs`. The public API is the one in
`docs/architecture.md` ("Snapshot API").

## Storage

`~/.local/share/skills-control/snapshots/<id>.tar.zst`, folder `0700`, file `0600`.

- `id` = local time `YYYYMMDD-HHMMSS-mmm` (plus `-N` if taken). Only ids of
  `[A-Za-z0-9_-]` are accepted, so an id never leaves the folder.
- Written as `.<id>.tar.zst.tmp` (`0600`, `create_new`), zstd with frame checksum,
  synced, **re-read and fully verified**, then renamed (RS-08). Names starting
  with `.` are never listed.
- Tar entries: `manifest.json` first, then `blobs/<sha256>`, one per distinct
  content (deduplicated across skills and harnesses).

### `manifest.json` (format version 1)

```jsonc
{
  "formatVersion": 1, "id": "...", "name": "...", "createdAt": "<RFC 3339, ms>",
  "automatic": false,
  "harnesses": [{                       // every detected harness, checked or not (RF-17)
    "id": "claude", "label": "Claude Code",
    "skills": [{                        // toggleable folders only (no built-ins, no plugin files)
      "id": "b", "path": "~/.local/share/skills-control/disabled/claude/b",
      "homePath": "~/.claude/skills/b", "enabled": false,
      "linkTarget": "/abs/or/relative",  // only when the skill itself is a link (RS-09)
      "hash": "<sha256 of [linkTarget, files]>",
      "files": [{ "path": "", "kind": "dir", "mode": 493 },
                { "path": "SKILL.md", "kind": "file", "mode": 420, "sha256": "..." },
                { "path": "x", "kind": "link", "mode": 511, "target": "..", "sha256": "..." }]
    }]
  }],
  "plugins": [{ "key": "name@marketplace", "enabled": true }],   // flags only (RF-18)
  "blobs": { "<sha256>": <size> }
}
```

For a skill that is a link, `files` hold the content of its target; links inside a
skill store their target and, when it is a file, a copy of its content (RS-09).
Configuration files are never stored (RS-07): only each skill's enabled flag and the
plugin flags.

## Verification

Reading an archive (diff, restore) checks: zstd/tar integrity, known `formatVersion`,
each blob's SHA-256 equals its name, every blob in the manifest present with its size.
Any failure → `La copia <file> está dañada (…); no se ha cambiado nada.` and nothing is
written — not even the automatic copy (criterion 12).

`snapshots()` lists archives whose manifest reads with a known format version (newest
first); full blob verification happens on diff and restore, so a copy damaged later
stays visible and the user is told it is damaged when using it.

## Diff (RF-19)

Per harness detected now, comparing stored entries by `homePath`:

| List | Meaning |
|---|---|
| `enable` / `disable` | restoring switches it (skill tick, or a Claude plugin flag with `skill = name@marketplace`) |
| `missing` | stored entry with no folder now |
| `modified` | folder exists, content hash differs |
| `newSince` | toggleable skill not in the copy (RF-23) |

`Item.harness` is the harness **label**.

## Restore (RF-20…RF-23)

1. Verify the archive; then write an automatic copy and keep the 5 newest automatic
   ones (manual copies are never removed, RF-22).
2. `full` only: missing skills are recreated at their enabled location byte-identical
   (modes, links as links; a link whose target is gone gets its target rebuilt from the
   copy). Modified ones are first moved to
   `~/.local/share/skills-control/replaced/<stamp>/<harness>/<skill>` (never deleted,
   RS-01), then rewritten. Stale moved-folder records are dropped.
   For a skill that is a link only the link itself is restored (A3): a link pointing
   elsewhere is moved to `replaced/…/<skill>.enlace` and the stored link is created; the
   folder a link points to is the user's (often a git checkout) and is never rewritten, even
   if its content differs from the copy. It is rebuilt from the copy only when it is gone.
   Such a skill may therefore still show as `modified` after a full restore.
3. Ticks: the engine's normal enable/disable per harness mechanism, plus plugin flags.
   All tick changes are saved as one action "Restaurar la copia «name»", so Deshacer
   reverts them together. Content changes are not undoable (restore the automatic copy
   instead); a content-only restore clears the previous undo.
4. `harnesses` limits everything to those ids or labels (empty = all, RF-21). Skills not
   in the copy are untouched and listed in `notice` (RF-23).

## Delete (RF-24)

Removes only `<id>.tar.zst`.
