// The only place that talks to the backend. Types mirror vibedeck-core.

export interface Commit {
  hash: string;
  short: string;
  time: number;
  author: string;
  subject: string;
}
export interface CommitDetails {
  body: string;
  /** Lines are null for binary files. */
  files: { path: string; added: number | null; removed: number | null }[];
}
export interface GitStatus {
  branch: string;
  changed: number;
  ahead: number;
  behind: number;
  upstream: boolean;
  remote: string | null;
  web: string | null;
}
export interface Check {
  name: string;
  ok: boolean;
  hint: string;
}
export interface Run {
  id: string;
  project: string;
  kind: "agent" | "build" | "deploy" | "shell";
  title: string;
  what: string;
  args: string;
  prompt: string;
  session: string;
  started: number;
  ended: number | null;
  exit_code: number | null;
  commit: string;
  /** Roadmap items the run works on. */
  items: string[];
}
export interface Project {
  path: string;
  name: string;
  description: string;
  exists: boolean;
  git: GitStatus | null;
  last_commit: Commit | null;
  technologies: string[];
  done: number;
  items: number;
  current: string | null;
  checks: Check[];
  config_error: string | null;
  last_build: Run | null;
  coverage: number | null;
}
export interface Agent {
  id: string;
  name: string;
  command: string;
  prompt: string[];
  session: string[];
  resume: string[];
  custom: boolean;
  path: string | null;
}
export interface Live {
  pid: number;
  cwd: string;
  session: string;
  name: string;
  status: string;
  started: number;
}
export interface Activity {
  running: Record<string, number>;
  runs: Run[];
  claude: Live[];
}
export interface Started {
  run: Run;
  paste: string | null;
}
export interface Preset {
  id: number;
  name: string;
  agent: string;
  args: string;
  prompt: string;
}
export interface Param {
  name: string;
  required: boolean;
  default: string;
}
export interface Recipe {
  name: string;
  doc: string;
  params: Param[];
  dependencies: string[];
}
export interface Recipes {
  standard: { name: string; recipe: string | null }[];
  all: Recipe[];
}
export interface ReleaseInfo {
  version: string;
  files: { path: string; size: number; modified: number }[];
  remote: string | null;
  dirty: boolean;
  pushed: boolean;
  github: boolean;
  gh: boolean;
  signing: string;
}
export interface Artifact {
  path: string;
  size: number;
  kind: string;
  blocked: string | null;
}
export interface Usage {
  total: number;
  source: number;
  git: number;
  build: number;
  dependencies: number;
  other: number;
  artifacts: Artifact[];
  others: Artifact[];
}
export interface Cleaned {
  path: string;
  freed: number;
  error: string | null;
}
export interface Target {
  name: string;
  recipe: string;
  args: string;
  url: string;
}
export interface Deployment {
  target: Target;
  current: Run | null;
  last: Run | null;
  behind: number | null;
}
export interface Release {
  tag: string;
  time: number;
  commit: string;
  local: boolean;
  github: "release" | "prerelease" | "draft" | null;
}
export interface NextRelease {
  last: string | null;
  commits: Commit[];
  items: string[];
  notes: string;
  suggestions: string[];
}
export interface CoverageFile {
  path: string;
  covered: number;
  total: number;
}
export interface Point {
  time: number;
  commit: string;
  covered: number;
  total: number;
}
export interface Tests {
  coverage: {
    files: CoverageFile[];
    covered: number;
    total: number;
    reports: string[];
    time: number;
    stale: boolean;
  } | null;
  history: Point[];
  last_test: Run | null;
}
export interface CoverageSource {
  text: string;
  lines: Record<string, number>;
}
export interface Config {
  name: string;
  description: string;
  platforms: string[];
  technologies: string[];
  license: string;
  versioning: { scheme: string };
  signing: { method: string; key: string; alias: string };
  github: { enabled: boolean; visibility: string };
  progress: { method: string; path: string; extra: string[] };
  artifacts: { paths: string[]; outputs: string[] };
  secrets: { allow: string[] };
  coverage: { reports: string[] };
  deploy: Target[];
  recipes: Record<string, string>;
}
export interface Proposal {
  path: string;
  exists: boolean;
  reason: string;
  content: string;
  diff: string;
  executable: boolean;
}
export interface Instructions {
  exists: boolean;
  text: string;
  rules: string[];
  claude_unlinked: boolean;
  others: string[];
}
export interface Migration {
  sources: { path: string; kind: "plan" | "knowledge" | "log" | "commands" | "notes"; tracked: boolean }[];
  prompt: string;
}
export interface Plan {
  config: Config;
  proposals: Proposal[];
  enable_hooks: boolean;
  notices: string[];
}
export interface Finding {
  id: string;
  kind: "secret" | "email" | "path";
  rule: string;
  place: string;
  value: string;
  file: string;
  line: number;
  commit: string;
  date: string;
  count: number;
  fingerprint: string;
}
export interface Report {
  findings: Finding[];
  commits: number;
  seconds: number;
}
export type ItemState = "open" | "doing" | "done";
export interface Item {
  id: string | null;
  title: string;
  state: ItemState;
  commits: string[];
  depth: number;
  notes: string;
  line: number;
}
export interface Milestone {
  title: string;
  target: string | null;
  items: Item[];
  line: number;
}
export interface Roadmap {
  exists: boolean;
  milestones: Milestone[];
  commits: Record<string, Commit>;
  missing: string[];
  unlinked: Commit[];
  activity: number[];
}
export interface Entry {
  /** `2027-01-31 14:05`, or only the day if the time is not known. */
  date: string;
  title: string;
  text: string;
  items: string[];
  commits: string[];
  images: string[];
  dir: string;
}
export interface Note {
  name: string;
  modified: number;
  preview: string;
}
export interface Attachment {
  path: string;
  size: number;
  modified: number;
}
export interface Environment {
  home: string;
  vscode: boolean;
  gitleaks: boolean;
  just: boolean;
  gh: boolean;
  version: string;
}
export type Edit =
  | { op: "set"; id: string; state?: ItemState; title?: string; notes?: string }
  | { op: "delete"; id: string }
  | { op: "link" | "unlink"; id: string; commit: string }
  | { op: "add_item"; milestone: number; title: string }
  | { op: "add_milestone"; title: string; target: string | null }
  | { op: "assign_ids" };

const mocked = import.meta.env.VITE_MOCK;

export async function call<T = void>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (mocked) return (await import("./mock")).handle(cmd, args) as T;
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function on<T>(event: string, f: (payload: T) => void): Promise<() => void> {
  if (mocked) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(event, (e) => f(e.payload));
}

export async function pickFolder(title: string, start?: string): Promise<string | null> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  return open({ directory: true, title, defaultPath: start });
}

export async function pickFiles(title: string, extensions?: string[]): Promise<string[]> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  return (
    (await open({ multiple: true, title, filters: extensions ? [{ name: "Images", extensions }] : undefined })) ?? []
  );
}

export const IMAGES = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"];
export const isImage = (p: string) => IMAGES.includes(p.split(".").pop()!.toLowerCase());
