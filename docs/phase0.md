# Phase 0 — Verifying the disable mechanism of each harness

Date: 17-12-2026. Covers PRD §12 "Fase 0" (S11) and feeds PRD §8 (S7).

## Method

Rule applied (PRD §8): *use the harness's own mechanism if it has been verified to work; if not, move the folder to a backup.*

- Every probe ran the real harness program with `HOME` pointed at a throw-away sandbox `/tmp/sc-phase0-XXXX`
  (plus `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `CODEX_HOME`,
  `PI_CODING_AGENT_DIR`, `CLAUDE_CONFIG_DIR`, `COPILOT_HOME` as applicable) and the working directory inside
  that sandbox. The real `~` (skills and configs) was never read for content nor written.
- The sandbox held only dummy skills named `skills-control-test-<dir>-{a,b}` in every candidate folder
  (`~/.agents/skills`, `~/.claude/skills`, `~/.config/opencode/skills`, `~/.codex/skills`, `~/.gemini/skills`,
  `~/.qwen/skills`, `~/.copilot/skills`, `~/.kiro/skills`, `~/.pi/agent/skills`, `~/.gentle-shell/agent/skills`).
  No credential files were copied; no LLM call was made.
- For each harness: find an offline command that prints the skills the harness would load, disable one dummy
  skill with the candidate mechanism, list again, re-enable, list again.
- When no offline listing exists, the installed program was read (bundle/binary strings) to establish the folders
  it reads and whether a disable mechanism exists.

Verdicts: **verified** (observed disabled and re-enabled offline) · **documented-unverified → move folder** ·
**not possible → locked**.

## Summary

| Harness | Version | Folders read (user level) | Mechanism for the app | Verdict |
|---|---|---|---|---|
| Gentle Shell | gentle-pi 5.4.0, pi-coding-agent 1.10.0 | `~/.gentle-shell/agent/skills`, `~/.agents/skills` | `"-<path>"` entry in `skills` of `~/.gentle-shell/agent/settings.json` | verified |
| Gentle Shell, built-in | gentle-pi package skills | package directory | none, shown with lock | not possible → locked |
| Pi | pi 1.3.0 and engine 1.10.0 | `~/.pi/agent/skills`, `~/.agents/skills` | `"-<path>"` entry in `skills` of `~/.pi/agent/settings.json` | verified |
| Claude Code | 2.1.351 | `~/.claude/skills` | move the folder | documented-unverified → move folder |
| Claude Code, plugins | 2.1.351 | plugin cache | `claude plugin disable/enable <plugin>` (whole plugin) | verified (config + `plugin list` status) |
| OpenCode | 2.4.6 | `~/.config/opencode/skills`, `~/.config/opencode/skill`, `~/.claude/skills`, `~/.agents/skills` | permission `skill` → `deny` in `~/.config/opencode/opencode.json` | verified at config-resolution level |
| Codex | codex-cli 0.177.3 | `~/.codex/skills`, `~/.agents/skills`, built-ins `~/.codex/skills/.system` | `[[skills.config]]` with `path = ".../SKILL.md"`, `enabled = false` | verified |
| Gemini | 0.55.1 | `~/.gemini/skills`, `~/.agents/skills` | `skills.disabled` in `~/.gemini/settings.json` (or `gemini skills disable --scope user`) | verified |
| Qwen | 0.14.5 | `~/.qwen/skills`, `~/.agents/skills` | move the folder | no native mechanism; listing needs auth → move folder |
| Copilot | 1.0.56 | `~/.copilot/skills` (others unconfirmed) | move the folder | documented-unverified → move folder |
| Kiro | IDE 0.10.78 | `~/.kiro/skills` | move the folder | documented-unverified → move folder |
| Trae | IDE 1.107.1 | `~/.trae/skills`, `~/.agents/skills` (setting, default on), peer `~/.trae-cn/skills` | move the folder | documented-unverified → move folder |
| Windsurf | not installed | `~/.codeium/windsurf/skills` | move the folder | no program → move folder |
| Antigravity | `agy` 1.6.0 (CLI) | `~/.gemini/antigravity/skills` (folder present), `~/.agents/skills`; binary also names `~/.gemini/config/skills` | move the folder | documented-unverified → move folder |

## Per-harness evidence

Below, `$SB` is the sandbox and `E` the sandbox environment prefix.

### Gentle Shell and Pi — verified

Source (pi-coding-agent 1.10.0): skills are read from `<agentDir>/skills` and `~/.agents/skills`; a
`"-<path>"` entry in `settings.json` `skills` excludes one (path absolute or `~/`), `docs/settings.md:160-165`,
`package-manager.js:563-584`. gentle-pi package skills are built-in and not affected by user `skills`
overrides (`resource-loader.js:392`) → locked. Exclusion was already checked on the real Gentle Shell
on 17-12-2026 (PRD).

Offline probe: RPC `get_commands` lists skills (source `"skill"`) without any model:

```
( printf '{"type":"get_commands","id":"1"}\n'; sleep 8 ) | env HOME=$SB PI_CODING_AGENT_DIR=<agentDir> \
  node .../pi-coding-agent/dist/bundle/cli.js --mode rpc --no-extensions --no-session
```

- Engine 1.10.0, `agentDir=$SB/.pi/agent`, settings `{"skills": ["-$SB/.pi/agent/skills/skills-control-test-pi-agent-b", "-~/.agents/skills/skills-control-test-agents-a"]}`
  → listed only `pi-agent-a`, `agents-b`. With `"skills": []` → all four back.
- Engine 1.10.0, `agentDir=$SB/.gentle-shell/agent`, `["-~/.gentle-shell/agent/skills/skills-control-test-gentle-shell-agent-a"]`
  → `gentle-shell-agent-a` gone, the rest listed.
- Installed `pi` 1.3.0 (`~/.pi/agent/bin/pi`), same RPC call, `["-~/.pi/agent/skills/skills-control-test-pi-agent-a"]`
  → `['pi-agent-b', 'agents-a', 'agents-b']`.

Note: an exclusion of a `~/.agents/skills` entry only affects that harness (it is in that harness's own
settings), so it does not leak into other harnesses that read the shared folder.

### Claude Code — documented-unverified → move folder

- `E claude -p "/skills"` → `/skills isn't available in this environment.` There is no `claude skills`
  subcommand; `claude doctor` reports nothing about skills. Listing loaded skills needs a signed-in session.
- The 2.1.351 binary contains `skillOverrides`, `"Turned off in settings (skillOverrides)"` and
  `"skillOverrides takes a state for each skill"`, so the setting exists, but it could not be observed working
  offline and public reports contradict each other. Per the PRD rule → **move the folder**.

### Claude Code plugins — verified

```
E claude plugin list                                    # 7 built-in plugins, all ✔ enabled
E claude plugin disable cc-plugin-agents-md@builtin    # ✔ Successfully disabled plugin
  → $SB/.claude/settings.json: {"enabledPlugins": {"cc-plugin-agents-md@builtin": false}}
  → plugin list: cc-plugin-agents-md@builtin  Status: ✘ disabled
E claude plugin enable cc-plugin-agents-md@builtin     # ✔ Successfully enabled; value becomes true
```

`disable` takes `--scope user|project|local` (default auto-detect) — the app must pass `--scope user`.
Only whole plugins can be toggled; their skills stay locked individually (PRD §8 "Skills de plugins").

### OpenCode — verified at config-resolution level

OpenCode 2.4.6 runs a background service; the CLI started one with the sandbox `HOME` (stopped afterwards
with `opencode service stop`). The service log shows the folders it watches:
`~/.claude/skills`, `~/.agents/skills`, `~/.config/opencode/skill`, `~/.config/opencode/skills`.

- `E opencode api GET /api/skill` (after the async load) → built-ins `opencode`, `report`, `browser` plus all six
  dummy skills from the three user folders.
- `E opencode debug agents` shows the resolved permission rules of each agent. Built-in `build` already carries
  `{"action":"skill","resource":"browser","effect":"deny"}`.
- V2 form `{"permissions":[{"action":"skill","resource":"skills-control-test-agents-a","effect":"deny"}]}` →
  after `opencode reload` the rule appears in the agent's permissions.
- V1 form (with a `//` comment) `{"permission":{"skill":{"*":"allow","skills-control-test-claude-b":"deny"}}}` →
  normalised by OpenCode into V2 `permissions` (`debug config` shows it); comments are accepted.
- Bundle source: the agent's skill list is filtered with `skills.filter(s => evaluate(rules,"skill",s.id).effect !== "deny")`.
  `/api/skill` itself is not agent-filtered (it also lists the denied built-in `browser`).

Not observed: a real session hiding the skill (needs credentials). Decision: use the permission
(**V2 `permissions` array** in `~/.config/opencode/opencode.json`), and call `opencode reload` if a service is
running. Benefit: denying in OpenCode does not touch `~/.claude/skills`, so it solves the shared-folder issue.

### Codex — verified

`codex debug prompt-input "hi"` renders the model-visible prompt offline, including the skills list.

- Baseline: `agents-a`, `agents-b`, `codex-a`, `codex-b` plus `.system` built-ins (`imagegen`, `openai-docs`,
  `skill-creator`, `skill-installer`, …). So `~/.codex/skills` **is** scanned (open question resolved).
- `[[skills.config]] path = "$SB/.codex/skills/skills-control-test-codex-b/SKILL.md"  enabled = false` → `codex-b` gone.
- Same with `path = "$SB/.agents/skills/skills-control-test-agents-a"` (folder) → **not** applied;
  with `.../skills-control-test-agents-a/SKILL.md` → applied. **`path` must point to the `SKILL.md` file.**
- `enabled = true` → both back. A `# comment` line in `config.toml` was kept and accepted.
- `.system/imagegen/SKILL.md` with `enabled = false` → `imagegen` gone, so built-ins can also be toggled.

The known upstream bug (skill still listed) did not reproduce in 0.177.3 with the `SKILL.md` path.

### Gemini — verified

- `E gemini skills list` works offline; reads `~/.gemini/skills` and `~/.agents/skills`.
- **Surprise:** `gemini skills disable <name>` defaults to `--scope workspace` and writes
  `<cwd>/.gemini/settings.json`. The first probe, run from the repository, created `.gemini/settings.json`
  in the repo (removed by the parent).
- `E gemini skills disable --scope user skills-control-test-gemini-b` →
  `Skill "…" disabled by adding it to the disabled list in user ($SB/.gemini/settings.json) settings.`;
  list shows `[Disabled]`. Same for `agents-a` (shared-folder skill, by name).
- `gemini skills enable <name>` has **no** `--scope`; it removes the name from user **and** workspace settings.
- Direct edit `{ // comment\n "skills": {"disabled": ["skills-control-test-gemini-a"]} }` in
  `~/.gemini/settings.json` → list shows `gemini-a [Disabled]`, comments accepted.

Decision: edit `skills.disabled` in `~/.gemini/settings.json` directly (fast, no workspace side effect).
The list is by **name**, so it hides every skill with that name regardless of folder.

### Qwen — no native mechanism → move folder

- `E qwen skills list` is taken as a prompt: `No auth type is selected…` No offline listing route.
- Source `/usr/lib/node_modules/@qwen-code/qwen-code/cli.js:19398` `SKILL_PROVIDER_CONFIG_DIRS = [".qwen", ".agents"]`,
  `getSkillsBaseDirs` (`cli.js:247347`) → user folders `~/.qwen/skills`, `~/.agents/skills`; plus bundled and
  extension skills. No disabled-skills setting found in the bundle → **move the folder**.

### Copilot — documented-unverified → move folder

`copilot help commands` lists only the interactive `/skills` command (needs sign-in); `copilot help config`
and `help environment` document no skills setting. The binary is packed (no readable strings).
Real `~/.copilot/skills` exists. → **move the folder**.

### Kiro — documented-unverified → move folder

IDE (`/usr/share/kiro`). `kiro.kiro-agent/dist/extension.js`: "Skills can be added to `~/.kiro/skills/`
(user-level) or `.kiro/skills/` (workspace-level)". No disable setting found → **move the folder**.

### Trae — documented-unverified → move folder

IDE (`/usr/share/trae`). Workbench reads `.trae/skills`; settings `ENABLE_AGENTS_DIR` ("Automatically load
agent skills from the .agents/skills folder", default true) and `ENABLE_PEER_PRODUCT_SKILLS` (`.trae ↔ .trae-cn`,
default true). A `disabledSkills` list in `~/.trae/skill-config.json` exists but is only used by the
`go-enhance` extension for its own built-in skill. → **move the folder**.

### Windsurf — no program → move folder

No `windsurf` on PATH; `~/.codeium/windsurf/skills` exists. → **move the folder**.

### Antigravity — documented-unverified → move folder

**Surprise:** an Antigravity CLI is installed as `agy` 1.6.0 (`~/.local/bin/agy`), but it has no skills
subcommand (only `plugin`, `mcp`, `agents`, …); `--print` needs sign-in. Binary strings mention
`~/.agents/skills`, `~/.gemini/config/skills`, `.gemini/skills`, `.claude/skills` and a protobuf
`skillOverrides` field (server-side). Real `~/.gemini/antigravity/skills` exists. → **move the folder**.

## Final mechanism per harness

| Harness | Mechanism used by the app |
|---|---|
| Gentle Shell | `"-<path>"` in `skills` of `~/.gentle-shell/agent/settings.json` |
| Gentle Shell built-in | locked |
| Pi | `"-<path>"` in `skills` of `~/.pi/agent/settings.json` |
| Claude Code | move the folder |
| Claude Code plugins | `claude plugin disable/enable <id> --scope user` (whole plugin) |
| OpenCode | `permissions` entry `{"action":"skill","resource":"<name>","effect":"deny"}` in `~/.config/opencode/opencode.json` |
| Codex | `[[skills.config]]` `path = "<dir>/SKILL.md"`, `enabled = false` in `~/.codex/config.toml` |
| Gemini | `skills.disabled` in `~/.gemini/settings.json` |
| Qwen, Copilot, Kiro, Trae, Windsurf, Antigravity | move the folder |

## Consequences for the shared folders

- Config-based exclusions (Gentle Shell, Pi, OpenCode, Codex, Gemini) affect only their own harness even when
  the skill lives in `~/.agents/skills` or `~/.claude/skills`.
- Moving a folder affects every harness that reads it: moving from `~/.claude/skills` also removes it from
  OpenCode (and possibly Copilot/Antigravity); moving from `~/.agents/skills` removes it from Pi, Gentle Shell,
  OpenCode, Codex, Gemini, Qwen and Trae. For move-folder harnesses whose skill sits in a shared folder the app
  must warn or lock rather than move silently.
- Gemini and OpenCode disable by **name**; Pi/Gentle Shell and Codex by **path**.

## Decisions after review

- OpenCode uses its native `permissions` deny entry: verified in the effective agent
  configuration (`opencode debug agents`), and it keeps OpenCode changes from removing
  skills from Claude Code's shared folder.
- Claude Code plugins are toggled by editing `enabledPlugins` in `~/.claude/settings.json`
  directly: the probe showed `claude plugin disable/enable --scope user` changes only that
  key, and a direct edit stays under the 200 ms target.
- Moving a skill out of a folder read by other harnesses (notably `~/.agents/skills`) is
  allowed but always warned about first, listing every affected harness (RF-13).
