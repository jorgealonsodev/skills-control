# Feature: skills-control v1

Implement `PRD.md` (v0.2) end to end: Rust core + Tauri 2 window that lists user skills by origin
and enables/disables them per harness, with undo, returned-skill warning and snapshots.
Branch `feat/skills-control-v1`. The PRD is the verbatim specification; specs below point at it.

## Specs

Each S# is the PRD text verbatim at the cited section (read `PRD.md`; never paraphrase it).

- S1: PRD §6 "Harnesses" RF-01, RF-02, RF-03.
- S2: PRD §6 "Lista" RF-04 … RF-08, and §5 "Interfaz" (tick states table, group tick, multi-select).
- S3: PRD §6 "Activar y desactivar" RF-09 … RF-13.
- S4: PRD §6 "Skills que vuelven" RF-14, RF-15, RF-16.
- S5: PRD §6 "Copias de seguridad" RF-17 … RF-24, and §5 "Ventana de copias".
- S6: PRD §7 "Grupos por origen" (order table, highest origin wins, same-name content comparison).
- S7: PRD §8 "Cómo se desactiva en cada harness", incl. "Carpetas compartidas" and "Skills de plugins".
- S8: PRD §9 "Seguridad de los datos" RS-01 … RS-10.
- S9: PRD §10 "Diseño técnico" (layout, `Harness` trait, state.json path, `.tar.zst` + SHA-256 manifest, dedup, `toml_edit`, comment-preserving JSON).
- S10: PRD §11 "Requisitos no funcionales".
- S11: PRD §12 "Fase 0": verify each mechanism and replace the §8 "Estado" column.
- S12: PRD §13 "Criterios de aceptación" 1–12.

## Tasks

| ID | Specs | Route | Status | Commit |
|---|---|---|---|---|
| T1 | S11, S7 | worker mxrudlbe → `docs/phase0.md`, PRD §8 updated | done | 186a136 |
| T2 | S1, S6, S9, S8 | base inline + workers mxrufrz4/mxruugui; 39 tests, clippy clean | done | 7b459b7, 2e75d97 |
| T3 | S3, S7, S8, S12(1,2,3,5,6,7,8) | workers mxrufrz4/mxruugui: adapters, engine, undo | done | 2e75d97 |
| T4 | S2, S3, S10 | frontend (Playwright vs mock) + Tauri shell; real run on sandbox (L9) | done | 1697df7, 44a51b8 |
| T5 | S7, S8, S11 | workers mxruzneg/mxrv1e6h: native OpenCode/Codex/Gemini; 60 non-snapshot tests green; commit after T6 (shared engine.rs) | done | 4141220 |
| T6 | S5, S8, S12(9–12) | worker mxruzwe9; docs/snapshots.md | done | 4141220 |
| T7 | S4, S10, S12(4) | returned warning in core (tests/returned.rs) + UI banner; `npx tauri build` → .deb 4 MB + AppImage 81 MB, .desktop/icons checked | done | 44a51b8, 178d4b4 |
| T8 | S8, S3, S12(2,8) | worker mxrvwtz4: B1 symlinked configs, B2 conflict dialog, review/verify advisories; 110 tests | done | a98d615, 8350bed |
| T9 | S8, S3 | review advisories round 2 (review-172f94370e29fc2e), worker mxrwe3va; 117 tests | done | 46eaa2e |
| T10 | S5, S8 (RS-01) | automatic "Estado inicial" snapshot on first run, never auto-pruned; worker mxrwlky5; 121 tests | done | 326c856 |
| T11 | S3 (RF-11) | review-ace2e5430f7e9e76 advisories: merge only failed-undo leftovers into resolve_conflict undo; release build without UI only blocks `tauri build`/bundles; rollback-failure test; partial-move on undo path recorded; migration save failure notice; worker mxrwqspw; 126 tests | done | 137dda8 |

## Log

- L1 (user, 17-12-2026): "/mnt/480GB/Proyectos/Personales/20261217_skills-control/20261217_skills-control_git/skills-control/PRD.md lleva a cabo el prd"
- L2 (user): "activa codegraph" → `codegraph init` run; index empty until source exists, `.codegraph/` gitignored.
- L3 (user): "para hacer pruebas crea un grupo de test o algo, de momento no toques las reales" → tests use a fake home; the app honours `SKILLS_CONTROL_HOME` (sandbox) and ships a script that creates a `skills-control-test-*` group there. Phase 0 probes only dummy `skills-control-test-*` skills and removes them afterwards; real skills are never toggled.
- L4 (user): "No me preguntes por nada hasta finalizar el desarrollo, importante no toques las skills que estan en funcionamiento" → no questions until done; Phase 0 probes run harness CLIs with `HOME` pointed at a temp sandbox, never the real config or real skills.
- L5 (decision): context backstop reached → T1, T2/T3 core and T4 frontend delegated to parallel workers with disjoint surfaces; `docs/architecture.md` is the binding core/UI contract. Slice boundary: 7b459b7 (base, 746 lines incl. tests/doc).
- L6 (evidence): core worker mxrufrz4 stalled (huge tool call) after writing engine/adapters without tests; resumed as mxruugui with small-file tests. UI worker: `harness` fields in Item/returned/failures accepted as id or label; core must document which.
- L7 (decision, Phase 0): native mechanisms for Gentle Shell/Pi (exclusion), OpenCode (V2 `permissions` deny by name), Codex (`[[skills.config]] path=<SKILL.md> enabled=false`, `.system` toggleable), Gemini (direct edit `skills.disabled`), Claude plugins (`enabledPlugins`). MoveFolder for Claude skills, Qwen, Copilot, Kiro, Trae, Windsurf, Antigravity. OpenCode also reads `~/.config/opencode/skill`; Trae reads `~/.agents/skills` and `~/.trae-cn`.
- L8 (evidence): T5 follow-ups kept as known limits: duplicate identical failures for name-based harnesses (dedupe in engine pending), no `opencode reload` call, foreign rules (OpenCode `*`/global deny, Codex entries with extra keys) shown disabled and not edited. `locked.rs` updated: Codex `.system` builtins toggleable per Phase 0.
- L9 (evidence): real app on sandbox (xdotool + screenshots): groups, locks, plugin group, gentle-ai note, disable go-testing (Claude move + OpenCode V2 deny), notice RF-12, Deshacer restored folder; but OpenCode config kept `"permissions": []` → criterion 2 ("configuraciones como estaban") not exact; fix delegated with failure dedupe.
- L10 (evidence): native review of 430767b approved (lineage review-1dddba030a09d838; 6 advisory findings: legacy `before` dropped on resave, missing-file restore dropped, silent backup loss, coverage gaps). Whole-branch review impossible (lens_context_budget_exceeded). Independent verify (Risk item 1): FAIL — B1 symlinked config replaced by regular file (fsutil atomic_write), B2 RS-03 conflict never asks (silent applied=0). Advisories: A1 cross-device partial copy, A2 check/rename race, A3 full restore replaces symlink target, A4 undo resets toggles of failed reverts; clippy needs ui/dist. Fix delegated as T8.
- L11 (decision): B2 design accepted (row note + conflict report on click + resolve_conflict Current/Disabled, undoable). A2 (check/rename race) left as known limit.
- L12 (evidence): T8 slice native review approved (review-172f94370e29fc2e) with 11 advisories; data-safety ones taken as T9.
- L13 (user): "igual deberia tener una base de datos propia sqlite, para guardar las skills, para que no se pierdan" → decision: no SQLite (duplicates snapshot content, breaks PRD §10 `.tar.zst` design, adds a second source of truth); gap addressed instead by T10: automatic initial snapshot on first run, kept forever. SQLite remains possible later as a history index over snapshots.
- L14 (evidence): T9 slice native review approved (review-ace2e5430f7e9e76) with 8 advisories; behavior ones queued as T11 after T10.
- L15 (evidence/decision): T10+T11 slice native review approved (review-aa9e0d07b4845ef0) with 5 advisories, kept as known follow-ups (no data loss): legacy failed-undo leftovers not merged after upgrade; initial snapshot not retried if it failed and the user acted in that session; advisories_t11 permission test unsafe as root; release guard relies on DEP_TAURI_DEV; initial-copy state save failure not surfaced. Also open: A2 check/rename race; real-harness "next session" checks for criteria 1 and 5 (need live sessions with credentials).
- L16 (user): "codex existe pero no lo localiza" / "mira el binario, si haces codex funciona" → cause: desktop-session PATH (systemd user env) lacks ~/.nvm/versions/node/*/bin and ~/.opencode/bin that .bashrc adds; codex/gemini live in nvm. Fix: Env::which also searches per-user install dirs (nvm newest first, opencode, bun, pnpm, volta, npm-global, ~/.local/bin, cargo, linuxbrew); PATH still wins. Tests in env.rs (RED observed).
