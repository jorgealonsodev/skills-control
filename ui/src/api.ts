// Single access point to the backend: Tauri commands when running inside the
// app (`withGlobalTauri`), an in-memory mock in a plain browser.

import type {
  ApplyReport, Keep, Overview, Plan, RestoreMode, SnapshotDiff, SnapshotInfo,
} from "./types.js";
import { createMock } from "./mock.js";

type Invoke = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

declare global {
  interface Window {
    __TAURI__?: { core: { invoke: Invoke } };
  }
}

function resolveInvoke(): Invoke {
  const tauri = window.__TAURI__;
  if (tauri && tauri.core && typeof tauri.core.invoke === "function") {
    return tauri.core.invoke.bind(tauri.core) as Invoke;
  }
  return createMock();
}

const invoke = resolveInvoke();

export const isMock = !window.__TAURI__;

export const api = {
  overview: (query: string | null) => invoke<Overview>("overview", { query }),
  setChecked: (ids: string[]) => invoke<Overview>("set_checked", { ids }),
  plan: (skills: string[], on: boolean) => invoke<Plan>("plan", { skills, on }),
  apply: (skills: string[], on: boolean) => invoke<ApplyReport>("apply", { skills, on }),
  setPlugin: (plugin: string, on: boolean) => invoke<ApplyReport>("set_plugin", { plugin, on }),
  undo: () => invoke<ApplyReport>("undo"),
  resolveConflict: (skill: string, harness: string, keep: Keep) =>
    invoke<ApplyReport>("resolve_conflict", { skill, harness, keep }),
  disableReturned: () => invoke<ApplyReport>("disable_returned"),
  dismissReturned: () => invoke<void>("dismiss_returned"),
  snapshotsList: () => invoke<SnapshotInfo[]>("snapshots_list"),
  snapshotCreate: (name: string) => invoke<SnapshotInfo>("snapshot_create", { name }),
  snapshotDiff: (id: string) => invoke<SnapshotDiff>("snapshot_diff", { id }),
  snapshotRestore: (id: string, mode: RestoreMode, harnesses: string[]) =>
    invoke<ApplyReport>("snapshot_restore", { id, mode, harnesses }),
  snapshotDelete: (id: string) => invoke<void>("snapshot_delete", { id }),
};
