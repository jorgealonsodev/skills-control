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
