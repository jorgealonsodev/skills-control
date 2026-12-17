// JSON contract with the core (docs/architecture.md, "Engine API").

export type Tick = "on" | "off" | "mixed" | "locked";

export interface Harness {
  id: string;
  label: string;
  dir: string;
  dirExists: boolean;
  program: string | null;
  checked: boolean;
  readOnly: string | null;
}

export interface Row {
  id: string;
  name: string;
  summary: string;
  tick: Tick;
  activeIn: string[];
  lockReason: string | null;
  note: string | null;
  otherOrigins: string[];
}

export interface Group {
  key: string;
  label: string;
  kind: "builtin" | "plugin" | "gentle-ai" | "repo" | "own";
  plugin: string | null;
  tick: Tick;
  enabled: number;
  total: number;
  rows: Row[];
}

export interface Returned {
  skill: string;
  harness: string;
}

export interface Overview {
  sandbox: boolean;
  firstRun: boolean;
  canUndo: boolean;
  undoLabel: string | null;
  harnesses: Harness[];
  groups: Group[];
  returned: Returned[];
  /** Set when the first-run "Estado inicial" copy could not be made. */
  startupNotice: string | null;
}

export interface Plan {
  warnings: string[];
}

export interface Failure {
  harness: string;
  skill: string;
  error: string;
}

/** RS-03: two copies of a skill for one place; paths with "~". */
export interface Conflict {
  skill: string;
  harness: string;
  harnessId: string;
  current: string;
  disabled: string;
}

export type Keep = "current" | "disabled";

export interface ApplyReport {
  applied: number;
  failures: Failure[];
  conflicts: Conflict[];
  notice: string;
  overview: Overview;
}

export interface SnapshotInfo {
  id: string;
  name: string;
  createdAt: string;
  automatic: boolean;
  /** The "Estado inicial" copy of the first launch; never pruned automatically. */
  initial: boolean;
  skillCount: number;
}

export interface Item {
  skill: string;
  harness: string;
}

export interface SnapshotDiff {
  enable: Item[];
  disable: Item[];
  missing: Item[];
  modified: Item[];
  newSince: Item[];
}

export type RestoreMode = "ticks" | "full";
