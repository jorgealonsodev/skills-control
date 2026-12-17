// Modal confirmation built on <dialog>.

import { h } from "./dom.js";
import { t } from "./i18n/es.js";

export interface ConfirmOptions {
  title: string;
  body: Node | string;
  ok?: string;
  cancel?: string;
  danger?: boolean;
}

export interface ChoiceOptions<T extends string> {
  title: string;
  body: Node | string;
  choices: { value: T; label: string; primary?: boolean }[];
  cancel: string;
}

/** Modal with several answers; resolves to the chosen value, or null when cancelled. */
export function choiceDialog<T extends string>(o: ChoiceOptions<T>): Promise<T | null> {
  return new Promise((resolve) => {
    const buttons = o.choices.map((c) =>
      h("button", { class: c.primary ? "primary" : "", value: c.value, type: "submit" }, c.label),
    );
    const dlg = h(
      "dialog",
      { class: "confirm choice", "aria-labelledby": "choice-title" },
      h(
        "form",
        { method: "dialog" },
        h("h2", { id: "choice-title" }, o.title),
        h("div", { class: "confirm-body" }, o.body),
        h("div", { class: "actions" }, h("button", { value: "", type: "submit" }, o.cancel), ...buttons),
      ),
    );
    dlg.addEventListener("close", () => {
      const v = o.choices.find((c) => c.value === dlg.returnValue);
      resolve(v ? v.value : null);
      dlg.remove();
    });
    document.body.appendChild(dlg);
    dlg.showModal();
    (buttons.find((_, i) => o.choices[i].primary) ?? buttons[0])?.focus();
  });
}

export function confirmDialog(o: ConfirmOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const okBtn = h("button", { class: o.danger ? "primary danger" : "primary", value: "ok", type: "submit" }, o.ok ?? t.accept);
    const dlg = h(
      "dialog",
      { class: "confirm", "aria-labelledby": "confirm-title" },
      h(
        "form",
        { method: "dialog" },
        h("h2", { id: "confirm-title" }, o.title),
        h("div", { class: "confirm-body" }, o.body),
        h(
          "div",
          { class: "actions" },
          h("button", { value: "cancel", type: "submit" }, o.cancel ?? t.cancel),
          okBtn,
        ),
      ),
    );
    dlg.addEventListener("close", () => {
      resolve(dlg.returnValue === "ok");
      dlg.remove();
    });
    document.body.appendChild(dlg);
    dlg.showModal();
    okBtn.focus();
  });
}
