// Single screen of PRD §5: harness chips, search, returned-skills banner,
// groups of skills with tri-state ticks, undo and backups.

import { api } from "./api.js";
import { openBackups } from "./backups.js";
import { choiceDialog, confirmDialog } from "./dialogs.js";
import { $, clear, h } from "./dom.js";
import { t } from "./i18n/es.js";
import type { ApplyReport, Conflict, Failure, Group, Keep, Overview, Row, Tick } from "./types.js";

// ---- state -----------------------------------------------------------------

let ov: Overview | null = null;
let query = "";
let busy = 0;
let firstLoad = true;
let showReturned = false;
const expanded = new Set<string>();
const selection = new Set<string>();
let anchor: string | null = null;
let focusKey: string | null = null; // "g:<group key>" or "r:<row id>"

const els = {
  sandbox: $("sandbox"),
  harnesses: $("harnesses"),
  search: $("search") as HTMLInputElement,
  backups: $("backups-btn") as HTMLButtonElement,
  undo: $("undo-btn") as HTMLButtonElement,
  banner: $("banner"),
  status: $("status"),
  working: $("working"),
  list: $("list"),
};

// ---- helpers ---------------------------------------------------------------

const filtering = () => query.trim().length > 0;
const labelOf = (id: string) => ov?.harnesses.find((x) => x.id === id || x.label === id)?.label ?? id;

/** Tick rule (PRD §5): on → disable; off / mixed → enable; locked → nothing. */
const targetOn = (tick: Tick): boolean | null => (tick === "locked" ? null : tick !== "on");

function aggregate(rows: Row[]): Tick {
  const live = rows.filter((r) => r.tick !== "locked");
  if (live.length === 0) return "locked";
  if (live.every((r) => r.tick === "on")) return "on";
  if (live.every((r) => r.tick === "off")) return "off";
  return "mixed";
}

/** Group tick; with a filter it only reflects (and acts on) the visible rows (RF-08). */
function groupTick(g: Group): Tick {
  if (g.plugin || !filtering()) return g.tick;
  return aggregate(g.rows);
}

function visibleRows(): Row[] {
  if (!ov) return [];
  return ov.groups.flatMap((g) => (isExpanded(g) ? g.rows : []));
}

function isExpanded(g: Group) {
  return filtering() || expanded.has(g.key);
}

async function run<T>(work: () => Promise<T>): Promise<T | undefined> {
  busy++;
  els.working.hidden = false;
  document.body.classList.add("busy");
  try {
    return await work();
  } catch (e) {
    showStatus(t.errorPrefix + (e instanceof Error ? e.message : String(e)), [], true);
    return undefined;
  } finally {
    busy--;
    if (busy === 0) {
      els.working.hidden = true;
      document.body.classList.remove("busy");
    }
  }
}

// ---- status (RF-10, RF-12) ---------------------------------------------------

function showStatus(text: string, failures: Failure[], error = false) {
  clear(els.status);
  if (!text && failures.length === 0) {
    els.status.hidden = true;
    return;
  }
  els.status.hidden = false;
  els.status.className = error || failures.length ? "status error" : "status";
  els.status.append(
    h(
      "div",
      { class: "status-body" },
      text ? h("p", {}, text) : null,
      failures.length
        ? h(
            "div",
            { class: "failures" },
            h("p", {}, h("strong", {}, t.failuresTitle)),
            h("ul", {}, failures.map((f) => h("li", {}, t.failureLine(f.skill, labelOf(f.harness), f.error)))),
          )
        : null,
    ),
    h("button", { class: "icon", title: t.close, "aria-label": t.close, onclick: () => showStatus("", []) }, "✕"),
  );
}

function handleReport(r: ApplyReport) {
  setOverview(r.overview);
  showStatus(r.notice, r.failures);
  if (r.conflicts?.length) void askConflicts(r.conflicts);
}

// ---- conflicts (RS-03): never overwrite, ask which copy to keep ----------------

async function askConflicts(conflicts: Conflict[]) {
  for (const c of conflicts) {
    const keep = await choiceDialog<Keep>({
      title: t.conflictTitle(c.skill, c.harness),
      body: h(
        "div",
        {},
        h("p", {}, h("strong", {}, t.conflictCurrent), " ", h("code", {}, c.current)),
        h("p", {}, h("strong", {}, t.conflictDisabled), " ", h("code", {}, c.disabled)),
        h("p", { class: "hint" }, t.conflictNote),
      ),
      choices: [
        { value: "current", label: t.keepCurrent, primary: true },
        { value: "disabled", label: t.keepDisabled },
      ],
      cancel: t.decideLater,
    });
    if (!keep) continue;
    const r = await run(() => api.resolveConflict(c.skill, c.harnessId, keep));
    if (r) {
      setOverview(r.overview);
      showStatus(r.notice, r.failures);
    }
  }
}

// ---- data flow ---------------------------------------------------------------

function setOverview(o: Overview) {
  ov = o;
  if (firstLoad) {
    firstLoad = false;
    if (o.startupNotice) showStatus(o.startupNotice, [], true);
    for (const g of o.groups) if (g.tick === "mixed") expanded.add(g.key);
  }
  const ids = new Set(o.groups.flatMap((g) => g.rows.map((r) => r.id)));
  for (const id of [...selection]) if (!ids.has(id)) selection.delete(id);
  render();
}

let reloadSeq = 0;
async function reload() {
  const seq = ++reloadSeq;
  const o = await run(() => api.overview(filtering() ? query.trim() : null));
  // Ignore answers that arrive after a newer search was sent.
  if (o && seq === reloadSeq) setOverview(o);
}

async function applyChange(skills: string[], on: boolean) {
  if (skills.length === 0) return;
  const plan = await run(() => api.plan(skills, on));
  if (!plan) return;
  if (plan.warnings.length) {
    const ok = await confirmDialog({
      title: t.confirmSharedTitle,
      body: h("div", {}, h("p", {}, t.confirmSharedIntro), h("ul", {}, plan.warnings.map((w) => h("li", {}, w)))),
      ok: t.apply,
    });
    if (!ok) return;
  }
  const r = await run(() => api.apply(skills, on));
  if (r) {
    if (filtering()) {
      // Keep the filtered view after the change.
      const o = await run(() => api.overview(query.trim()));
      if (o) r.overview = o;
    }
    handleReport(r);
  }
}

async function toggleRow(row: Row) {
  const on = targetOn(row.tick);
  if (on === null || busy) return;
  let targets = [row];
  if (selection.has(row.id) && selection.size > 1) {
    const all = ov?.groups.flatMap((g) => g.rows) ?? [];
    targets = all.filter((r) => selection.has(r.id) && r.tick !== "locked");
  }
  await applyChange(targets.map((r) => r.id), on);
}

async function toggleGroup(g: Group) {
  const tick = groupTick(g);
  const on = targetOn(tick);
  if (on === null || busy) return;
  if (g.plugin) {
    const r = await run(() => api.setPlugin(g.plugin as string, on));
    if (r) handleReport(r);
    return;
  }
  await applyChange(g.rows.filter((r) => r.tick !== "locked").map((r) => r.id), on);
}

// ---- rendering ---------------------------------------------------------------

function render() {
  if (!ov) return;
  els.sandbox.hidden = !ov.sandbox;
  renderHarnesses(ov);
  els.undo.disabled = !ov.canUndo;
  els.undo.title = ov.undoLabel ?? t.undoNothing;
  renderBanner(ov);
  renderList(ov);
}

function renderHarnesses(o: Overview) {
  clear(els.harnesses);
  for (const x of o.harnesses) {
    const missing = x.dirExists && !x.program;
    const title = [x.dir, missing ? t.programNotFound : "", x.readOnly ?? ""].filter(Boolean).join(" — ");
    els.harnesses.appendChild(
      h(
        "label",
        { class: `chip${x.checked ? " on" : ""}${missing ? " missing" : ""}${x.readOnly ? " readonly" : ""}`, title },
        h("input", { type: "checkbox", checked: x.checked, value: x.id, onchange: onHarnessChange }),
        h("span", {}, x.label),
        missing ? h("small", {}, t.programNotFound) : null,
        x.readOnly ? h("small", { class: "ro" }, `🔒 ${t.readOnly}`) : null,
      ),
    );
  }
}

async function onHarnessChange() {
  const ids = [...els.harnesses.querySelectorAll<HTMLInputElement>("input:checked")].map((i) => i.value);
  const o = await run(() => api.setChecked(ids));
  if (!o) return;
  if (filtering()) await reload();
  else setOverview(o);
}

function renderBanner(o: Overview) {
  clear(els.banner);
  if (o.returned.length === 0) {
    els.banner.hidden = true;
    return;
  }
  els.banner.hidden = false;
  els.banner.append(
    h(
      "div",
      { class: "banner-row" },
      h("span", { class: "banner-text" }, "⚠ ", t.returnedBanner(o.returned.length)),
      h(
        "span",
        { class: "banner-actions" },
        h("button", { "aria-expanded": String(showReturned), onclick: () => { showReturned = !showReturned; render(); } }, showReturned ? t.hide : t.view),
        h("button", { class: "primary", onclick: disableReturned }, t.disableAgain),
        h("button", { class: "icon", title: t.dismissTitle, "aria-label": t.dismiss, onclick: dismissReturned }, "✕"),
      ),
    ),
  );
  if (showReturned) {
    els.banner.append(h("ul", { class: "returned" }, o.returned.map((r) => h("li", {}, t.inHarness(r.skill, labelOf(r.harness))))));
  }
}

async function disableReturned() {
  const r = await run(() => api.disableReturned());
  if (r) {
    showReturned = false;
    handleReport(r);
  }
}

async function dismissReturned() {
  const ok = await run(async () => { await api.dismissReturned(); return true; });
  if (ok) {
    showReturned = false;
    await reload();
  }
}

function tickEl(tick: Tick, title: string, onClick: (e: MouseEvent) => void) {
  const glyph = tick === "on" ? "✓" : tick === "mixed" ? "–" : tick === "locked" ? "🔒" : "";
  return h(
    "button",
    {
      class: `tick ${tick}`,
      role: "checkbox",
      tabindex: "-1",
      "aria-checked": tick === "on" ? "true" : tick === "mixed" ? "mixed" : "false",
      "aria-disabled": tick === "locked" ? "true" : null,
      title,
      onclick: (e: MouseEvent) => {
        e.stopPropagation();
        onClick(e);
      },
    },
    glyph,
  );
}

function tickTitle(tick: Tick, lockReason: string | null) {
  if (tick === "locked") return lockReason ?? t.lockedDefault;
  return tick === "on" ? t.tickOn : tick === "off" ? t.tickOff : t.tickMixed;
}

function renderList(o: Overview) {
  const hadFocus = els.list.contains(document.activeElement);
  clear(els.list);
  const checked = o.harnesses.filter((x) => x.checked);
  if (checked.length === 0) {
    els.list.appendChild(h("p", { class: "empty" }, o.firstRun ? t.firstRunPrompt : t.noHarnessChecked));
    if (o.firstRun) els.harnesses.classList.add("attention");
    return;
  }
  els.harnesses.classList.remove("attention");
  if (o.groups.length === 0) {
    els.list.appendChild(h("p", { class: "empty" }, filtering() ? t.noResults : t.noSkills));
    return;
  }
  for (const g of o.groups) els.list.appendChild(renderGroup(g));
  if (selection.size > 1) {
    els.list.appendChild(h("p", { class: "selection-count", "aria-live": "polite" }, t.selectionCount(selection.size)));
  }
  // Keep a roving tab stop and restore focus.
  const items = focusables();
  let target = items.find((i) => i.dataset.focus === focusKey) ?? null;
  if (!target && items.length) {
    target = items[0];
  }
  if (target) {
    target.tabIndex = 0;
    if (hadFocus) target.focus();
  }
}

function renderGroup(g: Group) {
  const open = isExpanded(g);
  const tick = groupTick(g);
  const scoped = filtering();
  let title = g.plugin ? t.pluginGroupTitle : tick === "locked" ? t.groupLocked : tickTitle(tick, null);
  if (scoped && !g.plugin) title = `${title}. ${t.filterScopeTitle}`;
  const head = h(
    "div",
    {
      class: "group-head",
      role: "treeitem",
      "aria-expanded": String(open),
      tabindex: "-1",
      dataset: { focus: `g:${g.key}` },
      onclick: () => toggleExpand(g),
      onfocus: () => (focusKey = `g:${g.key}`),
    },
    h("span", { class: "chevron", "aria-hidden": "true" }, open ? "▾" : "▸"),
    tickEl(tick, title, () => void toggleGroup(g)),
    h("span", { class: "group-label" }, g.label),
    scoped ? h("span", { class: "scope", title: t.filterScopeTitle }, g.plugin ? t.pluginFilterNote : t.filterScope(g.rows.length)) : null,
    h("span", { class: "count" }, t.countOf(g.enabled, g.total)),
  );
  const box = h("div", { class: `group kind-${g.kind}`, role: "group" }, head);
  if (open) box.appendChild(h("div", { class: "rows" }, g.rows.map((r) => renderRow(r))));
  return box;
}

function renderRow(r: Row) {
  let state: string | null = null;
  if (r.tick === "mixed" && r.activeIn.length) {
    state = r.activeIn.length === 1 ? t.onlyIn(r.activeIn[0]) : t.activeIn(r.activeIn);
  }
  const rowTitle = [r.note, r.otherOrigins.length ? t.otherOrigins(r.otherOrigins) : null].filter(Boolean).join("\n");
  return h(
    "div",
    {
      class: `row${selection.has(r.id) ? " selected" : ""}`,
      role: "treeitem",
      "aria-selected": String(selection.has(r.id)),
      tabindex: "-1",
      title: rowTitle || null,
      dataset: { focus: `r:${r.id}`, id: r.id },
      onclick: (e: MouseEvent) => selectRow(r, e),
      onfocus: () => (focusKey = `r:${r.id}`),
    },
    tickEl(r.tick, tickTitle(r.tick, r.lockReason), () => void toggleRow(r)),
    h("span", { class: "name" }, r.name),
    h("span", { class: "summary" }, r.summary),
    state ? h("span", { class: "state" }, state) : null,
    r.note ? h("span", { class: "note", title: r.note, "aria-label": r.note }, "⚠") : null,
  );
}

function toggleExpand(g: Group) {
  if (filtering()) return;
  if (expanded.has(g.key)) expanded.delete(g.key);
  else expanded.add(g.key);
  focusKey = `g:${g.key}`;
  render();
  focusCurrent();
}

/** Multi-select (PRD §5): Ctrl toggles, Shift selects a range. */
function selectRow(r: Row, e: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) {
  const ids = visibleRows().map((x) => x.id);
  if (e.shiftKey && anchor && ids.includes(anchor)) {
    const [a, b] = [ids.indexOf(anchor), ids.indexOf(r.id)].sort((x, y) => x - y);
    if (!(e.ctrlKey || e.metaKey)) selection.clear();
    for (const id of ids.slice(a, b + 1)) selection.add(id);
  } else if (e.ctrlKey || e.metaKey) {
    if (selection.has(r.id)) selection.delete(r.id);
    else selection.add(r.id);
    anchor = r.id;
  } else {
    selection.clear();
    selection.add(r.id);
    anchor = r.id;
  }
  focusKey = `r:${r.id}`;
  render();
  focusCurrent();
}

function focusables(): HTMLElement[] {
  return [...els.list.querySelectorAll<HTMLElement>("[data-focus]")];
}

function focusCurrent() {
  const items = focusables();
  const el = items.find((i) => i.dataset.focus === focusKey);
  items.forEach((i) => (i.tabIndex = -1));
  if (el) {
    el.tabIndex = 0;
    el.focus();
  }
}

// ---- keyboard (PRD §11) ------------------------------------------------------

function findByFocus(key: string): { group?: Group; row?: Row } {
  if (!ov) return {};
  if (key.startsWith("g:")) return { group: ov.groups.find((g) => g.key === key.slice(2)) };
  const id = key.slice(2);
  for (const g of ov.groups) {
    const row = g.rows.find((r) => r.id === id);
    if (row) return { row, group: g };
  }
  return {};
}

els.list.addEventListener("keydown", (e) => {
  const items = focusables();
  const cur = (document.activeElement as HTMLElement | null)?.dataset?.focus;
  if (!cur) return;
  const idx = items.findIndex((i) => i.dataset.focus === cur);
  const { group, row } = findByFocus(cur);
  const move = (to: number) => {
    const next = items[Math.max(0, Math.min(items.length - 1, to))];
    if (!next) return;
    focusKey = next.dataset.focus ?? null;
    if (e.shiftKey && focusKey?.startsWith("r:")) {
      const target = findByFocus(focusKey).row;
      if (target) {
        if (!anchor && row) anchor = row.id;
        selectRow(target, { ctrlKey: false, metaKey: false, shiftKey: true });
        return;
      }
    }
    focusCurrent();
  };
  switch (e.key) {
    case "ArrowDown": e.preventDefault(); move(idx + 1); break;
    case "ArrowUp": e.preventDefault(); move(idx - 1); break;
    case "Home": e.preventDefault(); move(0); break;
    case "End": e.preventDefault(); move(items.length - 1); break;
    case "ArrowRight":
      if (group && !row && !isExpanded(group)) { e.preventDefault(); toggleExpand(group); }
      break;
    case "ArrowLeft":
      e.preventDefault();
      if (row && group) { focusKey = `g:${group.key}`; focusCurrent(); }
      else if (group && isExpanded(group)) toggleExpand(group);
      break;
    case "Enter":
      e.preventDefault();
      if (group && !row) toggleExpand(group);
      else if (row) selectRow(row, e);
      break;
    case " ":
      e.preventDefault();
      if (row) void toggleRow(row);
      else if (group) void toggleGroup(group);
      break;
    case "Escape":
      if (selection.size) { selection.clear(); render(); focusCurrent(); }
      break;
  }
});

document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
    e.preventDefault();
    els.search.focus();
    els.search.select();
  } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && document.activeElement !== els.search && !document.querySelector("dialog[open]")) {
    e.preventDefault();
    if (!els.undo.disabled) els.undo.click();
  }
});

// ---- search (RF-07) ------------------------------------------------------------

let searchTimer: number | undefined;
els.search.addEventListener("input", () => {
  window.clearTimeout(searchTimer);
  searchTimer = window.setTimeout(() => {
    query = els.search.value;
    void reload();
  }, 120);
});
els.search.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && els.search.value) {
    e.preventDefault();
    els.search.value = "";
    query = "";
    void reload();
  } else if (e.key === "ArrowDown" || e.key === "Enter") {
    e.preventDefault();
    const first = focusables()[0];
    if (first) { focusKey = first.dataset.focus ?? null; focusCurrent(); }
  }
});

// ---- toolbar -------------------------------------------------------------------

els.undo.addEventListener("click", async () => {
  if (!ov?.canUndo) return;
  const r = await run(() => api.undo());
  if (r) handleReport(r);
});

els.backups.addEventListener("click", () => {
  openBackups({
    harnesses: () => ov?.harnesses ?? [],
    run,
    onReport: handleReport,
    onNotice: (text) => showStatus(text, []),
  });
});

// ---- texts and start -------------------------------------------------------------

function applyStaticTexts() {
  document.title = t.appTitle;
  for (const el of document.querySelectorAll<HTMLElement>("[data-t]")) {
    const key = el.dataset.t as keyof typeof t;
    const v = t[key];
    if (typeof v === "string") el.textContent = v;
  }
  els.search.placeholder = t.searchPlaceholder;
  els.sandbox.title = t.sandboxTitle;
}

applyStaticTexts();
void reload();
