// "Copias de seguridad" window (PRD §5 "Ventana de copias", RF-17 … RF-24).

import { api } from "./api.js";
import { confirmDialog } from "./dialogs.js";
import { clear, formatDate, h } from "./dom.js";
import { t } from "./i18n/es.js";
import type { ApplyReport, Harness, Item, RestoreMode, SnapshotDiff, SnapshotInfo } from "./types.js";

export interface BackupsContext {
  harnesses: () => Harness[];
  run: <T>(work: () => Promise<T>) => Promise<T | undefined>;
  onReport: (r: ApplyReport) => void;
  onNotice: (text: string) => void;
}

const snapName = (s: SnapshotInfo) => (s.initial ? t.initialBackup : s.automatic ? t.automatic : s.name);

export function openBackups(ctx: BackupsContext) {
  const labelOf = (id: string) => ctx.harnesses().find((x) => x.id === id || x.label === id)?.label ?? id;
  const list = h("div", { class: "snap-list", role: "list" });
  const detail = h("div", { class: "snap-detail", "aria-live": "polite" });
  const nameInput = h("input", {
    type: "text", id: "snap-name", placeholder: t.backupNamePlaceholder, "aria-label": t.backupNameLabel,
  });

  const create = async (ev: Event) => {
    ev.preventDefault();
    const info = await ctx.run(() => api.snapshotCreate(nameInput.value.trim()));
    if (!info) return;
    nameInput.value = "";
    ctx.onNotice(t.backupCreated(snapName(info)));
    await refresh();
  };

  const dlg = h(
    "dialog",
    { class: "backups", "aria-labelledby": "backups-title" },
    h(
      "header",
      {},
      h("h2", { id: "backups-title" }, t.backupsTitle),
      h("button", { class: "icon", title: t.close, "aria-label": t.close, onclick: () => dlg.close() }, "✕"),
    ),
    h("form", { class: "snap-create", onsubmit: create }, nameInput, h("button", { type: "submit", class: "primary" }, t.createBackup)),
    list,
    detail,
  );
  dlg.addEventListener("close", () => dlg.remove());

  async function refresh() {
    const snaps = await ctx.run(() => api.snapshotsList());
    if (!snaps) return;
    clear(list);
    if (snaps.length === 0) list.appendChild(h("p", { class: "muted" }, t.noBackups));
    for (const s of snaps) {
      list.appendChild(
        h(
          "div",
          { class: s.initial ? "snap initial" : "snap", role: "listitem", dataset: { id: s.id } },
          h("span", { class: "snap-name", title: s.initial ? t.initialHint : s.name }, s.initial ? `📌 ${snapName(s)}` : snapName(s)),
          h("span", { class: "snap-date" }, formatDate(s.createdAt)),
          h("span", { class: "snap-count" }, t.skillsCount(s.skillCount)),
          s.initial ? h("small", { class: "snap-hint muted", style: "grid-column: 1 / -1" }, t.initialHint) : null,
          h(
            "span",
            { class: "snap-actions" },
            h("button", { onclick: () => showDiff(s) }, t.viewChanges),
            h("button", { onclick: () => showRestore(s) }, t.restore),
            h("button", { class: "danger", onclick: () => remove(s) }, t.delete),
          ),
        ),
      );
    }
  }

  function itemsBlock(title: string, items: Item[], cls = "") {
    if (items.length === 0) return null;
    return h(
      "section",
      { class: `diff-sec ${cls}` },
      h("h4", {}, `${title} (${items.length})`),
      h("ul", {}, items.map((i) => h("li", {}, t.inHarness(i.skill, labelOf(i.harness))))),
    );
  }

  function diffView(d: SnapshotDiff, mode: RestoreMode | null) {
    const blocks = [
      itemsBlock(t.diffEnable, d.enable, "enable"),
      itemsBlock(t.diffDisable, d.disable, "disable"),
      itemsBlock(t.diffMissing, d.missing, mode === "ticks" ? "skipped" : ""),
      itemsBlock(t.diffModified, d.modified, mode === "ticks" ? "skipped" : ""),
      itemsBlock(t.diffNewSince, d.newSince, "skipped"),
    ].filter(Boolean);
    const box = h("div", { class: "diff" }, blocks.length ? blocks : h("p", { class: "muted" }, t.diffNone));
    if (mode === "ticks" && (d.missing.length || d.modified.length)) {
      box.appendChild(h("p", { class: "muted" }, t.restoreNotRecovered));
    }
    return box;
  }

  async function showDiff(s: SnapshotInfo) {
    const d = await ctx.run(() => api.snapshotDiff(s.id));
    if (!d) return;
    clear(detail);
    detail.append(h("h3", {}, t.diffTitle(snapName(s))), diffView(d, null));
  }

  async function showRestore(s: SnapshotInfo) {
    const d = await ctx.run(() => api.snapshotDiff(s.id));
    if (!d) return;
    clear(detail);
    const detected = ctx.harnesses().filter((x) => x.dirExists);
    let mode: RestoreMode = "ticks";
    const chosen = new Set(detected.map((x) => x.id));
    const preview = h("div", {});
    const confirmBtn = h("button", { class: "primary", type: "button" }, t.restoreConfirm);
    const warn = h("p", { class: "error", hidden: true }, t.restoreNoHarness);

    const matches = (i: Item) => detected.some((x) => chosen.has(x.id) && (x.id === i.harness || x.label === i.harness));
    const update = () => {
      const f = (items: Item[]) => items.filter(matches);
      clear(preview);
      preview.appendChild(diffView({
        enable: f(d.enable), disable: f(d.disable), missing: f(d.missing),
        modified: f(d.modified), newSince: f(d.newSince),
      }, mode));
      confirmBtn.disabled = chosen.size === 0;
      warn.hidden = chosen.size > 0;
    };

    const radio = (value: RestoreMode, label: string, help: string) =>
      h(
        "label",
        { class: "radio" },
        h("input", {
          type: "radio", name: "restore-mode", value, checked: value === mode,
          onchange: () => { mode = value; update(); },
        }),
        h("span", {}, h("strong", {}, label), h("small", {}, help)),
      );

    const harnessBoxes = detected.map((x) =>
      h(
        "label",
        { class: "chip" },
        h("input", {
          type: "checkbox", checked: true, value: x.id,
          onchange: (e: Event) => {
            if ((e.target as HTMLInputElement).checked) chosen.add(x.id); else chosen.delete(x.id);
            update();
          },
        }),
        x.label,
      ),
    );

    confirmBtn.addEventListener("click", async () => {
      const r = await ctx.run(() => api.snapshotRestore(s.id, mode, [...chosen]));
      if (!r) return;
      ctx.onReport(r);
      dlg.close();
    });

    detail.append(
      h("h3", {}, t.restoreTitle(snapName(s))),
      h("fieldset", {}, h("legend", {}, t.restoreMode), radio("ticks", t.restoreTicks, t.restoreTicksHelp), radio("full", t.restoreFull, t.restoreFullHelp)),
      h("fieldset", {}, h("legend", {}, t.restoreHarnesses), h("div", { class: "chips" }, harnessBoxes)),
      preview,
      h("p", { class: "muted" }, t.restoreAutoNote),
      warn,
      h("div", { class: "actions" }, h("button", { type: "button", onclick: () => clear(detail) }, t.cancel), confirmBtn),
    );
    update();
    confirmBtn.focus();
  }

  async function remove(s: SnapshotInfo) {
    const ok = await confirmDialog({ title: t.deleteTitle, body: s.initial ? t.deleteInitialConfirm : t.deleteConfirm(snapName(s)), ok: t.delete, danger: true });
    if (!ok) return;
    const done = await ctx.run(async () => { await api.snapshotDelete(s.id); return true; });
    if (!done) return;
    ctx.onNotice(t.backupDeleted);
    clear(detail);
    await refresh();
  }

  document.body.appendChild(dlg);
  dlg.showModal();
  nameInput.focus();
  void refresh();
}
