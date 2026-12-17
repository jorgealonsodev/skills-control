// In-memory stand-in for the Tauri backend so the UI runs in a plain browser.
// Sample data only; nothing here touches the disk.
// URL flags: ?firstRun (no harness checked), ?noReturned (no banner), ?noSandbox,
// ?initialFailed (the first-run "Estado inicial" copy could not be made).

import type {
  ApplyReport, Conflict, Failure, Group, Harness, Item, Overview, Plan, Row, SnapshotDiff,
  SnapshotInfo, Tick,
} from "./types.js";
import { formatDate } from "./dom.js";

type State = "on" | "off" | "locked";

interface MockSkill {
  id: string;
  name: string;
  description: string;
  origin: string;
  has: Record<string, State>;
  note?: string;
  otherOrigins?: string[];
  lockReason?: string;
  /** Harnesses with a stored disabled copy whose place is taken again (RS-03). */
  stored?: string[];
}

interface MockGroup {
  id: string;
  label: string;
  kind: Group["kind"];
  plugin: string | null;
}

interface Snapshot {
  info: SnapshotInfo;
  states: Record<string, Record<string, State>>;
}

const LATENCY_MS = 120;

const STORED_NOTE = "Hay una copia desactivada guardada y otra instalada; al pulsar su tick podrás elegir cuál conservar.";
const STORED_PATH = (h: string, id: string) => `~/.local/share/skills-control/disabled/${h}/${id}`;

const HARNESSES: Harness[] = [
  { id: "claude", label: "Claude Code", dir: "~/.claude/skills", dirExists: true, program: "/usr/bin/claude", checked: true, readOnly: null },
  { id: "opencode", label: "OpenCode", dir: "~/.config/opencode/skills", dirExists: true, program: "/usr/bin/opencode", checked: true, readOnly: null },
  { id: "gentle-shell", label: "Gentle Shell", dir: "~/.gentle-shell/agent/skills", dirExists: true, program: "/usr/bin/gentle-shell", checked: true, readOnly: null },
  { id: "codex", label: "Codex", dir: "~/.codex/skills", dirExists: true, program: null, checked: false, readOnly: null },
  { id: "gemini", label: "Gemini", dir: "~/.gemini/skills", dirExists: true, program: "/usr/bin/gemini", checked: false, readOnly: "No se puede escribir en ~/.gemini/settings.json (permiso denegado)" },
];

const GROUPS: MockGroup[] = [
  { id: "builtin", label: "De serie", kind: "builtin", plugin: null },
  { id: "plugin:figma", label: "figma (plugin)", kind: "plugin", plugin: "figma@claude-plugins" },
  { id: "gentle-ai", label: "gentle-ai", kind: "gentle-ai", plugin: null },
  { id: "repo:usestrix/strix", label: "usestrix/strix", kind: "repo", plugin: null },
  { id: "own", label: "Tuyas", kind: "own", plugin: null },
];

const PLUGIN_LOCK = "Forma parte del plugin figma: se activa o desactiva entero con el tick del grupo.";
const BUILTIN_LOCK = "Viene con Gentle Shell (paquete gentle-pi) y no se puede desactivar.";

function sk(id: string, origin: string, description: string, has: Record<string, State>, extra: Partial<MockSkill> = {}): MockSkill {
  return { id, name: id, description, origin, has, ...extra };
}

function initialSkills(): MockSkill[] {
  const all = (s: State): Record<string, State> => ({ claude: s, opencode: s, "gentle-shell": s, codex: s });
  return [
    sk("sdd-init", "builtin", "Initialize spec-driven development in a project. Creates the folders.", { "gentle-shell": "locked" }, { lockReason: BUILTIN_LOCK }),
    sk("sdd-apply", "builtin", "Apply the tasks of an approved change. Runs tests first.", { "gentle-shell": "locked" }, { lockReason: BUILTIN_LOCK }),
    sk("figma-implement", "plugin:figma", "Turn Figma frames into production code. Uses the MCP server.", { claude: "locked" }, { lockReason: PLUGIN_LOCK }),
    sk("figma-tokens", "plugin:figma", "Extract design tokens from a Figma file. Exports JSON.", { claude: "locked" }, { lockReason: PLUGIN_LOCK }),
    sk("figma-review", "plugin:figma", "Review an implementation against its Figma design.", { claude: "locked" }, { lockReason: PLUGIN_LOCK }),
    sk("branch-pr", "gentle-ai", "Create Gentle AI pull requests with the issue-first workflow. Checks labels.", all("on")),
    sk("go-testing", "gentle-ai", "Apply focused Go testing patterns. Table tests and fakes.", all("off")),
    sk("judgment-day", "gentle-ai", "Run two blind reviewers in parallel and reconcile their findings.", { claude: "on", opencode: "off", "gentle-shell": "off" }),
    sk("skill-creator", "gentle-ai", "Create new agent skills following the spec. Validates front matter.", all("on"), { note: "Hay una skill propia con el mismo nombre y distinto contenido", otherOrigins: ["Tuyas (Codex)"] }),
    sk("strix-recon", "repo:usestrix/strix", "Map the attack surface of an authorized target. Passive first.", { claude: "on", opencode: "on" }),
    sk("strix-report", "repo:usestrix/strix", "Write a pentest report from findings.", { claude: "on", opencode: "on" }),
    sk("seo-audit", "own", "Audit a website for technical SEO issues. Lighthouse and crawl.", { claude: "on", opencode: "on" }),
    sk("seo-keywords", "own", "Research keywords for a topic and cluster them.", { claude: "on", opencode: "on" }, { stored: ["claude"] }),
    sk("broken-skill", "own", "Example skill whose change fails in OpenCode.", { claude: "on", opencode: "on" }),
    sk("pdf-tools", "own", "Fill, split and merge PDF files. Requires qpdf.", { claude: "off", opencode: "off", "gentle-shell": "off" }),
    sk("codex-only", "own", "Only present in Codex.", { codex: "on" }),
  ];
}

function firstSentence(s: string): string {
  const m = /^(.*?[.!?])(\s|$)/.exec(s);
  return m ? m[1] : s;
}

function delay<T>(value: T): Promise<T> {
  return new Promise((resolve) => setTimeout(() => resolve(value), LATENCY_MS));
}

function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

export function createMock() {
  const params = new URLSearchParams(location.search);
  const harnesses = clone(HARNESSES);
  let firstRun = params.has("firstRun");
  if (firstRun) harnesses.forEach((h) => (h.checked = false));
  let skills = initialSkills();
  let pluginOn = true;
  let returned: Item[] = params.has("noReturned")
    ? []
    : [{ skill: "seo-audit", harness: "Claude Code" }, { skill: "seo-keywords", harness: "Claude Code" }, { skill: "seo-audit", harness: "OpenCode" }];
  let last: { label: string; skills: MockSkill[]; pluginOn: boolean } | null = null;
  const snapshots: Snapshot[] = [];

  const label = (id: string) => harnesses.find((h) => h.id === id)?.label ?? id;
  const checked = () => harnesses.filter((h) => h.checked).map((h) => h.id);
  const canWrite = (id: string) => !harnesses.find((h) => h.id === id)?.readOnly;
  const pendingOf = (s: MockSkill) => (s.stored ?? []).filter((h) => checked().includes(h));
  const conflictOf = (s: MockSkill, h: string): Conflict => ({
    skill: s.id,
    harness: label(h),
    harnessId: h,
    current: `${harnesses.find((x) => x.id === h)?.dir ?? "~"}/${s.id}`,
    disabled: STORED_PATH(h, s.id),
  });
  const statesOf = () => Object.fromEntries(skills.map((s) => [s.id, { ...s.has }]));

  function rowOf(s: MockSkill): Row | null {
    const present = checked().filter((h) => h in s.has);
    if (present.length === 0) return null;
    const toggleable = present.filter((h) => s.has[h] !== "locked" && canWrite(h));
    let tick: Tick;
    if (toggleable.length === 0) tick = "locked";
    else if (toggleable.every((h) => s.has[h] === "on")) tick = "on";
    else if (toggleable.every((h) => s.has[h] === "off")) tick = "off";
    else tick = "mixed";
    const readOnlyReason = present.map((h) => harnesses.find((x) => x.id === h)?.readOnly).find(Boolean);
    return {
      id: s.id,
      name: s.name,
      summary: firstSentence(s.description),
      tick,
      activeIn: tick === "mixed" ? toggleable.filter((h) => s.has[h] === "on").map(label) : [],
      lockReason: tick === "locked" ? s.lockReason ?? readOnlyReason ?? "Este harness no permite desactivarla" : null,
      note: [s.note, pendingOf(s).length ? STORED_NOTE : null].filter(Boolean).join(". ") || null,
      otherOrigins: s.otherOrigins ?? [],
    };
  }

  function overview(query: string | null): Overview {
    const q = (query ?? "").trim().toLowerCase();
    const groups: Group[] = [];
    for (const grp of GROUPS) {
      const rows: Row[] = [];
      for (const s of skills.filter((x) => x.origin === grp.id)) {
        if (q && !s.name.toLowerCase().includes(q) && !s.description.toLowerCase().includes(q)) continue;
        const r = rowOf(s);
        if (r) rows.push(r);
      }
      if (rows.length === 0) continue;
      let tick: Tick;
      if (grp.plugin) tick = pluginOn ? "on" : "off";
      else {
        const live = rows.filter((r) => r.tick !== "locked");
        if (live.length === 0) tick = "locked";
        else if (live.every((r) => r.tick === "on")) tick = "on";
        else if (live.every((r) => r.tick === "off")) tick = "off";
        else tick = "mixed";
      }
      const enabled = grp.plugin
        ? (pluginOn ? rows.length : 0)
        : rows.filter((r) => r.tick === "on" || r.tick === "locked").length;
      groups.push({ key: grp.id, label: grp.label, kind: grp.kind, plugin: grp.plugin, tick, enabled, total: rows.length, rows });
    }
    return {
      sandbox: !params.has("noSandbox"),
      firstRun,
      canUndo: last !== null,
      undoLabel: last ? `Deshacer: ${last.label}` : null,
      harnesses: clone(harnesses),
      groups,
      returned: clone(returned),
      startupNotice: params.has("initialFailed")
        ? "No se pudo hacer la copia «Estado inicial» de tus skills: sin permiso de escritura. Puedes hacer una copia a mano en Copias."
        : null,
    };
  }

  function remember(text: string) {
    last = { label: text, skills: clone(skills), pluginOn };
  }

  function apply(ids: string[], on: boolean): ApplyReport {
    remember(`${on ? "activar" : "desactivar"} ${ids.length === 1 ? ids[0] : ids.length + " skills"}`);
    const failures: Failure[] = [];
    const conflicts: Conflict[] = [];
    let applied = 0;
    for (const s of skills.filter((x) => ids.includes(x.id))) {
      for (const h of pendingOf(s)) conflicts.push(conflictOf(s, h));
      for (const h of checked()) {
        if (pendingOf(s).includes(h)) continue;
        const st = s.has[h];
        if (st === undefined || st === "locked" || !canWrite(h)) continue;
        if (s.id === "broken-skill" && h === "opencode") {
          failures.push({ harness: label(h), skill: s.id, error: "permiso denegado al escribir ~/.config/opencode/opencode.json" });
          continue;
        }
        if (st !== (on ? "on" : "off")) {
          s.has[h] = on ? "on" : "off";
          applied++;
        }
      }
    }
    return { applied, failures, conflicts, notice: "El cambio se verá en la próxima sesión de cada harness.", overview: overview(null) };
  }

  function diff(snap: Snapshot): SnapshotDiff {
    const d: SnapshotDiff = { enable: [], disable: [], missing: [], modified: [], newSince: [] };
    const now = statesOf();
    for (const [skill, hs] of Object.entries(snap.states)) {
      for (const [h, st] of Object.entries(hs)) {
        const cur = now[skill]?.[h];
        if (cur === undefined) d.missing.push({ skill, harness: h });
        else if (st === "on" && cur === "off") d.enable.push({ skill, harness: h });
        else if (st === "off" && cur === "on") d.disable.push({ skill, harness: h });
      }
    }
    if (snap.states["branch-pr"] && !snap.info.automatic) d.modified.push({ skill: "branch-pr", harness: "claude" });
    for (const [skill, hs] of Object.entries(now)) {
      for (const h of Object.keys(hs)) if (snap.states[skill]?.[h] === undefined) d.newSince.push({ skill, harness: h });
    }
    return d;
  }

  let seq = 0;
  function makeSnapshot(name: string, automatic: boolean, states = statesOf(), when = new Date(), initial = false): Snapshot {
    const info: SnapshotInfo = {
      id: `snap-${++seq}`,
      name: name || formatDate(when.toISOString()),
      createdAt: when.toISOString(),
      automatic,
      initial,
      skillCount: Object.keys(states).length,
    };
    const snap = { info, states: clone(states) };
    snapshots.unshift(snap);
    // RF-22: keep the 5 most recent automatic ones; the initial copy is never pruned.
    const autos = snapshots.filter((s) => s.info.automatic && !s.info.initial);
    for (const old of autos.slice(5)) snapshots.splice(snapshots.indexOf(old), 1);
    return snap;
  }

  // Sample snapshots: one with SEO skills off and an extra skill now gone.
  {
    if (!params.has("initialFailed")) makeSnapshot("Estado inicial", false, statesOf(), new Date(Date.now() - 7 * 86400000), true);
    const older = statesOf();
    older["seo-audit"] = { claude: "off", opencode: "off" };
    older["old-skill"] = { claude: "on" };
    delete older["codex-only"];
    makeSnapshot("Antes de limpiar SEO", false, older, new Date(Date.now() - 86400000));
    makeSnapshot("", true, statesOf(), new Date(Date.now() - 3600000));
  }

  const find = (id: string) => {
    const s = snapshots.find((x) => x.info.id === id);
    if (!s) throw "No existe esa copia";
    return s;
  };

  const handlers: Record<string, (a: Record<string, unknown>) => unknown> = {
    overview: (a) => overview((a.query as string | null) ?? null),
    set_checked: (a) => {
      const ids = a.ids as string[];
      harnesses.forEach((h) => (h.checked = ids.includes(h.id)));
      firstRun = false;
      return overview(null);
    },
    plan: (a): Plan => {
      const ids = a.skills as string[];
      const warnings: string[] = [];
      if (!(a.on as boolean) && ids.includes("strix-recon")) {
        warnings.push("Desactivar strix-recon en Claude Code mueve ~/.claude/skills/strix-recon: también deja de verse en OpenCode, que lee esa carpeta.");
      }
      return { warnings };
    },
    apply: (a) => apply(a.skills as string[], a.on as boolean),
    set_plugin: (a) => {
      remember(`${a.on ? "activar" : "desactivar"} el plugin ${a.plugin as string}`);
      pluginOn = a.on as boolean;
      return { applied: 1, failures: [], conflicts: [], notice: "El cambio se verá en la próxima sesión de Claude Code.", overview: overview(null) };
    },
    undo: () => {
      if (!last) throw "No hay nada que deshacer";
      skills = last.skills;
      pluginOn = last.pluginOn;
      last = null;
      return { applied: 1, failures: [], conflicts: [], notice: "Deshecho. El cambio se verá en la próxima sesión de cada harness.", overview: overview(null) };
    },
    resolve_conflict: (a) => {
      const s = skills.find((x) => x.id === a.skill);
      const h = a.harness as string;
      if (!s || !(s.stored ?? []).includes(h)) {
        return { applied: 0, failures: [{ harness: label(h), skill: String(a.skill), error: `Ya no hay dos copias de «${String(a.skill)}» entre las que elegir.` }], conflicts: [], notice: "", overview: overview(null) };
      }
      const keep = a.keep as "current" | "disabled";
      remember(`${keep === "current" ? "Conservar la instalada" : "Recuperar la desactivada"} «${s.id}»`);
      s.stored = (s.stored ?? []).filter((x) => x !== h);
      s.has[h] = "on";
      returned = returned.filter((r) => !(r.skill === s.id && (r.harness === label(h) || r.harness === h)));
      const where = keep === "current" ? `La copia desactivada sigue guardada en ${STORED_PATH(h, s.id)}.` : `La que estaba instalada se ha guardado en ${STORED_PATH(h, s.id)}.1.`;
      return { applied: 1, failures: [], conflicts: [], notice: `Los cambios se verán en la próxima sesión de cada harness. ${where}`, overview: overview(null) };
    },
    disable_returned: () => {
      remember("desactivar otra vez las skills que volvieron");
      const idOf = (l: string) => harnesses.find((h) => h.label === l || h.id === l)?.id ?? l;
      for (const r of returned) {
        const s = skills.find((x) => x.id === r.skill);
        const h = idOf(r.harness);
        if (s && s.has[h] === "on") s.has[h] = "off";
      }
      const n = returned.length;
      returned = [];
      return { applied: n, failures: [], conflicts: [], notice: "El cambio se verá en la próxima sesión de cada harness.", overview: overview(null) };
    },
    dismiss_returned: () => {
      returned = [];
      return null;
    },
    snapshots_list: () => snapshots.map((s) => s.info),
    snapshot_create: (a) => makeSnapshot(((a.name as string) ?? "").trim(), false).info,
    snapshot_diff: (a) => diff(find(a.id as string)),
    snapshot_restore: (a) => {
      const snap = find(a.id as string);
      const hs = a.harnesses as string[];
      makeSnapshot("", true);
      remember(`restaurar «${snap.info.name}»`);
      let applied = 0;
      for (const s of skills) {
        for (const h of hs) {
          const want = snap.states[s.id]?.[h];
          if (want && want !== "locked" && s.has[h] !== undefined && s.has[h] !== want) {
            s.has[h] = want;
            applied++;
          }
        }
      }
      if (a.mode === "full") {
        for (const [id, st] of Object.entries(snap.states)) {
          if (skills.some((s) => s.id === id)) continue;
          const has = Object.fromEntries(Object.entries(st).filter(([h]) => hs.includes(h)));
          if (Object.keys(has).length) {
            skills.push(sk(id, "own", "Recuperada de una copia.", has));
            applied++;
          }
        }
      }
      return { applied, failures: [], conflicts: [], notice: "Restaurada. El cambio se verá en la próxima sesión de cada harness.", overview: overview(null) };
    },
    snapshot_delete: (a) => {
      snapshots.splice(snapshots.indexOf(find(a.id as string)), 1);
      return null;
    },
  };

  return async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
    const h = handlers[cmd];
    if (!h) throw `Comando desconocido: ${cmd}`;
    return delay(h(args) as T);
  };
}
