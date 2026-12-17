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
| T1 | S11, S7 | worker mxrudlbe → `docs/phase0.md`, PRD §8 updated | running | |
| T2 | S1, S6, S9, S8 | base inline (7b459b7: env, skill, fsutil, jsonedit); rest worker mxrufrz4 | running | 7b459b7 |
| T3 | S3, S7, S8, S12(1,2,3,5,6,7,8) | worker mxrufrz4 (with T2): adapters, engine, undo | running | |
| T4 | S2, S3, S10 | worker mxrufrz5: ui/ frontend vs docs/architecture.md contract; then src-tauri wiring | running | |
| T5 | S7, S11 | inline: OpenCode, Codex, Gemini, move-folder adapters | todo | |
| T6 | S5, S8, S12(9–12) | inline: snapshots create/diff/restore/delete | todo | |
| T7 | S4, S10, S12(4) | inline: returned-skills warning, `.deb` + AppImage | todo | |

## Log

- L1 (user, 17-12-2026): "/mnt/480GB/Proyectos/Personales/20261217_skills-control/20261217_skills-control_git/skills-control/PRD.md lleva a cabo el prd"
- L2 (user): "activa codegraph" → `codegraph init` run; index empty until source exists, `.codegraph/` gitignored.
- L3 (user): "para hacer pruebas crea un grupo de test o algo, de momento no toques las reales" → tests use a fake home; the app honours `SKILLS_CONTROL_HOME` (sandbox) and ships a script that creates a `skills-control-test-*` group there. Phase 0 probes only dummy `skills-control-test-*` skills and removes them afterwards; real skills are never toggled.
- L4 (user): "No me preguntes por nada hasta finalizar el desarrollo, importante no toques las skills que estan en funcionamiento" → no questions until done; Phase 0 probes run harness CLIs with `HOME` pointed at a temp sandbox, never the real config or real skills.
- L5 (decision): context backstop reached → T1, T2/T3 core and T4 frontend delegated to parallel workers with disjoint surfaces; `docs/architecture.md` is the binding core/UI contract. Slice boundary: 7b459b7 (base, 746 lines incl. tests/doc).
