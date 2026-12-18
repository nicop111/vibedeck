import {
  call,
  on,
  type Activity,
  type Agent,
  type Environment,
  type Finding,
  type Item,
  type Migration,
  type Project,
  type Run,
  type Started,
} from "./api";

export type Page = "overview" | "agents" | "disk" | "settings" | "new" | "import" | "project";
export type Tab =
  | "roadmap"
  | "agents"
  | "instructions"
  | "build"
  | "tests"
  | "releases"
  | "progress"
  | "notes"
  | "secrets"
  | "disk"
  | "setup";
export interface TermTab {
  run: Run;
  running: boolean;
  code: number | null;
  paste: string | null;
  key: number;
}
export interface StartRequest {
  project?: string;
  agent?: string;
  args?: string;
  prompt?: string;
  title?: string;
  files?: string[];
  /** Roadmap items the agent will work on. */
  items?: string[];
}
export interface Question {
  title: string;
  body?: string;
  code?: string;
  action: string;
  danger?: boolean;
  input?: string;
  done: (r: string | null) => void;
}

class AppState {
  page = $state<Page>("overview");
  project = $state("");
  tab = $state<Tab>("roadmap");
  projects = $state<Project[]>([]);
  loaded = $state(false);
  agents = $state<Agent[]>([]);
  activity = $state<Activity>({ running: {}, runs: [], claude: [] });
  env = $state<Environment>({ home: "", vscode: false, gitleaks: true, just: true, gh: false, version: "" });
  terms = $state<TermTab[]>([]);
  term = $state("");
  dock = $state({ open: false, height: 340, max: false });
  toasts = $state<{ id: number; text: string; bad: boolean }[]>([]);
  question = $state<Question | null>(null);
  starting = $state<StartRequest | null>(null);
  theme = $state("auto");
  dark = $state(false);
  closing = $state(false);
  /** Goes up whenever something may have changed on disk; views reload on it. */
  version = $state(0);

  current = $derived(this.projects.find((p) => p.path === this.project));

  go(page: Page, project = "", tab?: Tab) {
    this.page = page;
    if (project) {
      if (project !== this.project && !tab) this.tab = "roadmap";
      this.project = project;
    }
    if (tab) this.tab = tab;
    if (this.dock.max) this.dock.max = false;
  }

  /** Take a project off the list after a confirmation. Its files stay. */
  async removeProject(p: Project) {
    const runs = this.runsIn(p.path);
    const body = [
      "Its files stay as they are. If you import it again, its sessions and builds are back.",
      runs.length && `These are still running and will be stopped:\n${runs.map((r) => `- ${r.title}`).join("\n")}`,
    ];
    const yes = await this.confirm({
      title: `Remove ${p.name} from vibedeck?`,
      body: body.filter(Boolean).join("\n\n"),
      action: "Remove",
      danger: true,
    });
    if (!yes) return;
    if ((await this.try(call("project_remove", { project: p.path }))) === undefined) return;
    for (const t of this.terms.filter((t) => t.run.project === p.path)) this.closeTerm(t.run.id);
    if (this.project === p.path) {
      if (this.page === "project") this.page = "overview";
      this.project = "";
    }
    await Promise.all([this.refresh(), this.poll()]);
    this.toast(`${p.name} was removed. Its files were not changed.`);
  }

  /** Open the start dialog with the task to move old plans and rules into the standard structure. */
  async migrate(project: string) {
    const m = await this.try(call<Migration>("migration", { project }));
    if (m) this.starting = { project, prompt: m.prompt, title: "Migrate to the vibedeck structure" };
  }

  /** Open the start dialog with the task to implement roadmap items. */
  async implement(project: string, items: Item[]) {
    const ids = items.flatMap((i) => i.id ?? []);
    const prompt = await this.try(call<string>("roadmap_implement", { project, ids }));
    const title = items.length === 1 ? `${ids[0]}: ${items[0]!.title}` : `Implement ${ids.join(", ")}`;
    if (prompt) this.starting = { project, prompt, title, items: ids };
  }

  /** Open the start dialog with the task to link commits to the roadmap items they belong to. */
  async linkCommits(project: string) {
    const prompt = await this.try(call<string>("roadmap_link", { project }));
    if (prompt) this.starting = { project, prompt, title: "Link commits to the roadmap" };
  }

  /** Open the start dialog with the task to remove findings of the secret scan from the history. */
  async fixSecrets(project: string, findings: Finding[]) {
    const prompt = await this.try(call<string>("secrets_fix", { findings }));
    if (prompt) this.starting = { project, prompt, title: "Remove secrets from the history" };
  }

  name(path: string) {
    return this.projects.find((p) => p.path === path)?.name ?? path.split("/").pop() ?? path;
  }

  toast(text: string, bad = false) {
    const id = Math.random();
    this.toasts.push({ id, text, bad });
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), bad ? 9000 : 4000);
  }

  /** Run a backend call and show its error. Returns undefined on failure. */
  async try<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      return await p;
    } catch (e) {
      this.toast(String(e), true);
      return undefined;
    }
  }

  confirm(q: Omit<Question, "done" | "input">): Promise<boolean> {
    return new Promise((r) => (this.question = { ...q, done: (x) => r(x !== null) }));
  }

  ask(title: string, input = "", action = "Save"): Promise<string | null> {
    return new Promise((r) => (this.question = { title, input, action, done: r }));
  }

  async refresh() {
    const p = await this.try(call<Project[]>("overview"));
    if (p) this.projects = p;
    this.loaded = true;
    this.version++;
  }

  async poll() {
    try {
      this.activity = await call<Activity>("activity");
    } catch {
      // Shown by the next deliberate action.
    }
  }

  runsIn(project: string) {
    return this.activity.runs.filter((r) => r.project === project);
  }

  /** Claude Code sessions started outside vibedeck. */
  get outside() {
    const own = new Set(this.activity.runs.map((r) => r.session).filter(Boolean));
    return this.activity.claude.filter((c) => !own.has(c.session));
  }

  status(run: Run): string {
    const quiet = this.activity.running[run.id];
    if (quiet === undefined) return "ended";
    if (run.kind !== "agent") return "running";
    const live = this.activity.claude.find((c) => c.session && c.session === run.session);
    if (live) return live.status === "busy" ? "working" : live.status === "idle" ? "waiting for you" : live.status;
    return quiet < 5 ? "working" : "quiet";
  }

  /** Show a started or finished run in the dock. */
  show(run: Run, running: boolean, paste: string | null = null) {
    const old = this.terms.find((t) => t.run.id === run.id);
    if (old) {
      if (running && !old.running) Object.assign(old, { running, code: null, key: old.key + 1 });
    } else {
      this.terms.push({ run, running, code: run.exit_code, paste, key: 0 });
    }
    this.term = run.id;
    this.dock.open = true;
  }

  async launch(cmd: string, args: Record<string, unknown>): Promise<Run | undefined> {
    const s = await this.try(call<Started>(cmd, args));
    if (!s) return;
    this.show(s.run, true, s.paste);
    void this.poll();
    return s.run;
  }

  private exits = new Map<string, (code: number | null) => void>();

  /** Run a recipe and wait until it ends. */
  async recipeDone(project: string, recipe: string): Promise<number | null | undefined> {
    let early: Map<string, number | null> | null = new Map();
    const off = await on<{ id: string; code: number | null }>("run-exit", (e) => early?.set(e.id, e.code));
    const run = await this.launch("run_recipe", { project, recipe, args: "" });
    if (!run) {
      off();
      return undefined;
    }
    const code = early.has(run.id)
      ? early.get(run.id)!
      : await new Promise<number | null>((r) => this.exits.set(run.id, r));
    early = null;
    off();
    return code;
  }

  closeTerm(id: string) {
    this.terms = this.terms.filter((t) => t.run.id !== id);
    if (this.term === id) this.term = this.terms.at(-1)?.run.id ?? "";
    if (!this.terms.length) this.dock = { ...this.dock, open: false, max: false };
  }

  setTheme(t: string) {
    this.theme = t;
    this.dark = t === "dark" || (t === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = this.dark ? "dark" : "light";
  }

  async init() {
    this.setTheme((await call<string | null>("setting_get", { key: "theme" }).catch(() => null)) ?? "auto");
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => this.setTheme(this.theme));
    await on<{ id: string; code: number | null }>("run-exit", (e) => {
      const t = this.terms.find((t) => t.run.id === e.id);
      if (t) Object.assign(t, { running: false, code: e.code });
      if (t && (t.run.kind === "build" || t.run.kind === "deploy"))
        this.toast(
          `${t.run.title}: ${e.code === 0 ? "finished" : "failed"} (${this.name(t.run.project)})`,
          e.code !== 0,
        );
      this.exits.get(e.id)?.(e.code);
      this.exits.delete(e.id);
      void this.poll();
      void this.refresh();
    });
    await on("close-requested", () => (this.closing = true));
    void this.try(call<Environment>("environment")).then((e) => e && (this.env = e));
    void this.loadAgents();
    void this.poll();
    await this.refresh();
    setInterval(() => void this.poll(), 4000);
    setInterval(() => document.hasFocus() && void this.refresh(), 20000);
    window.addEventListener("focus", () => void this.refresh());
  }

  async loadAgents() {
    const a = await this.try(call<Agent[]>("agent_list"));
    if (a) this.agents = a;
  }
}

export const app = new AppState();
