// Made-up backend for screenshots and UI work in a browser (VITE_MOCK=1).
import type {
  Activity,
  Agent,
  Commit,
  Deployment,
  Entry,
  NextRelease,
  Plan,
  Project,
  Recipes,
  Release,
  ReleaseInfo,
  Report,
  Roadmap,
  Run,
  Tests,
  Usage,
} from "./api";

const now = Math.floor(Date.now() / 1000);
const H = 3600,
  D = 86400,
  MB = 1 << 20,
  GB = 1 << 30;
const iso = (d: number) => new Date((now + d * D) * 1000).toISOString().slice(0, 10);
const base = "/home/user/dev";
const commit = (n: number, subject: string, t: number): Commit => ({
  hash: n.toString(16).padStart(7, "a").padEnd(40, "0"),
  short: n.toString(16).padStart(7, "a"),
  time: now - t,
  author: "user",
  subject,
});
const run = (
  id: string,
  project: string,
  kind: Run["kind"],
  title: string,
  what: string,
  t: number,
  o: Partial<Run> = {},
): Run => ({
  id,
  project: `${base}/${project}`,
  kind,
  title,
  what,
  args: "",
  prompt: title,
  session: `s-${id}`,
  started: now - t,
  ended: now - t + 73,
  exit_code: 0,
  commit: "aaaa12f",
  items: [],
  ...o,
});
const live = { ended: null, exit_code: null };
const runs: Run[] = [
  run("1", "weather-station", "agent", "R5: Show the forecast as a chart", "claude", 1500, {
    ...live,
    items: ["R5", "R6"],
  }),
  run("2", "paper-reader", "agent", "Fix the import of scanned documents", "codex", 700, live),
  run("3", "weather-station", "agent", "Plan the project", "claude", 3 * D),
  run("4", "weather-station", "build", "build", "build", 2 * H),
  run("5", "weather-station", "build", "test", "test", 3 * H, { exit_code: 101 }),
  run("6", "weather-station", "build", "release", "release", 2 * D),
];
const names = ["Git repository", "vibedeck.toml", "justfile", "AGENTS.md", "ROADMAP.md", "Secret scan hook"];
const project = (
  name: string,
  description: string,
  technologies: string[],
  done: number,
  items: number,
  current: string | null,
  t: number,
  subject: string,
  o: Partial<Project> = {},
  missing: string[] = [],
): Project => ({
  path: `${base}/${name}`,
  name,
  description,
  exists: true,
  technologies,
  done,
  items,
  current,
  config_error: null,
  last_build: null,
  coverage: null,
  git: {
    branch: "main",
    changed: 0,
    ahead: 0,
    behind: 0,
    upstream: true,
    remote: "x",
    web: `https://github.com/user/${name}`,
  },
  last_commit: commit(t, subject, t),
  checks: names.map((n) => ({ name: n, ok: !missing.includes(n), hint: "Missing" })),
  ...o,
});
const projects: Project[] = [
  project(
    "weather-station",
    "Local weather sensor dashboard with forecasts",
    ["tauri"],
    5,
    11,
    "M2: Forecasts",
    40 * 60,
    "Draw wind direction",
    {
      last_build: runs[3]!,
      coverage: 81.7,
      git: {
        branch: "main",
        changed: 3,
        ahead: 2,
        behind: 0,
        upstream: true,
        remote: "x",
        web: "https://github.com/user/weather-station",
      },
    },
  ),
  project(
    "paper-reader",
    "Reads and annotates scientific papers",
    ["rust", "android"],
    12,
    14,
    "M3: Sync",
    5 * H,
    "Keep highlights when a file moves",
  ),
  project("recipe-box", "", ["android"], 0, 0, null, 9 * D, "Import recipes from a link", {}, [
    "vibedeck.toml",
    "AGENTS.md",
    "ROADMAP.md",
    "Secret scan hook",
  ]),
  project("home-scripts", "Backups and other small helpers", ["python"], 4, 4, null, 30 * D, "Rotate old backups", {
    git: { branch: "main", changed: 0, ahead: 0, behind: 0, upstream: false, remote: null, web: null },
  }),
];
const c = [
  commit(1, "Read sensor values over Bluetooth", 40 * D),
  commit(2, "Store measurements in SQLite", 33 * D),
  commit(3, "Draw temperature curve", 20 * D),
  commit(4, "Fetch the forecast", 6 * D),
  commit(5, "Draw wind direction", 40 * 60),
  commit(6, "Update dependencies", 2 * D),
  commit(7, "Fix rounding of rainfall", 4 * D),
];
const item = (id: number, title: string, state: "open" | "doing" | "done", commits: number[] = [], notes = "") => ({
  id: `R${id}`,
  title,
  state,
  commits: commits.map((i) => c[i]!.short),
  depth: 0,
  notes,
  line: id,
});
const roadmap: Roadmap = {
  exists: true,
  missing: [],
  unlinked: [c[5]!, c[6]!],
  commits: Object.fromEntries(c.map((x) => [x.short, x])),
  activity: Array.from({ length: 150 }, (_, i) => now - Math.floor(((i * i * 37) % 170) * D * (0.5 + (i % 5) / 8))),
  milestones: [
    {
      title: "M1: Measurements",
      target: iso(-20),
      line: 100,
      items: [
        item(1, "Read the sensor", "done", [0]),
        item(2, "Store measurements", "done", [1]),
        item(3, "Temperature curve", "done", [2]),
      ],
    },
    {
      title: "M2: Forecasts",
      target: iso(24),
      line: 101,
      items: [
        item(4, "Fetch the forecast", "done", [3]),
        item(5, "Show the forecast as a chart", "doing", [4], "Temperature and wind for the next three days."),
        item(6, "Warn about frost", "open"),
      ],
    },
    {
      title: "M3: Release",
      target: null,
      line: 102,
      items: [item(7, "Debian package", "open"), item(8, "Translations", "open")],
    },
  ],
};
const usage = (s: number, g: number, b: number, d: number, o: number): Usage => ({
  total: s + g + b + d + o,
  source: s,
  git: g,
  build: b,
  dependencies: d,
  other: o,
  artifacts: [
    { path: "target", size: b, kind: "build", blocked: null },
    { path: "ui/node_modules", size: d, kind: "dependencies", blocked: null },
  ].filter((a) => a.size),
  others: o ? [{ path: "data", size: o, kind: "other", blocked: null }] : [],
});
const usages: Record<string, Usage> = {
  "weather-station": usage(48 * MB, 26 * MB, 2.3 * GB, 293 * MB, 0),
  "paper-reader": usage(90 * MB, 140 * MB, 4.1 * GB, 0, 620 * MB),
  "recipe-box": usage(30 * MB, 12 * MB, 420 * MB, 0, 0),
  "home-scripts": usage(2 * MB, 3 * MB, 0, 910 * MB, 4 * MB),
};
const shot = (a: string, b: string, n: number) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="600"><rect width="960" height="600" fill="${a}"/><rect x="40" y="40" width="250" height="520" rx="16" fill="${b}"/><rect x="320" y="40" width="600" height="330" rx="16" fill="${b}"/><polyline fill="none" stroke="#257de0" stroke-width="6" points="${Array.from({ length: 12 }, (_, i) => `${350 + i * 49},${210 + Math.sin(i / n) * 90}`).join(" ")}"/><rect x="320" y="400" width="285" height="160" rx="16" fill="${b}"/><rect x="635" y="400" width="285" height="160" rx="16" fill="${b}"/></svg>`;
const entries: Entry[] = [
  {
    date: `${iso(0)} 14:05`,
    title: "Forecast chart with wind direction",
    text: "The forecast is fetched every hour. The chart shows **wind arrows** below the temperature curve.",
    items: ["R4", "R5"],
    commits: [c[3]!.short, c[4]!.short],
    images: ["p/wind-light.svg", "p/wind-dark.svg"],
    dir: "a",
  },
  {
    date: `${iso(-20)} 09:30`,
    title: "Temperature curve",
    text: "Hover shows the exact value.",
    items: ["R3"],
    commits: [c[2]!.short],
    images: ["p/curve-light.svg"],
    dir: "b",
  },
];
const standard = [
  "setup",
  "build",
  "release",
  "run",
  "test",
  "coverage",
  "format",
  "lint",
  "clean",
  "version",
  "secrets",
];
const docs = [
  "One-time setup after cloning",
  "Build everything for development",
  "Build the Debian package",
  "Run the app with a live-reloading UI",
  "Run all tests",
  "Measure which lines the tests cover",
  "Format all code",
  "Check formatting and lints",
  "Remove all build artifacts",
  "Print the version",
  "Scan the whole git history",
];
const recipes: Recipes = {
  standard: standard.map((name) => ({ name, recipe: name })),
  all: standard.map((name, i) => ({ name, doc: docs[i]!, params: [], dependencies: [] })),
};
const config = {
  name: "recipe-box",
  description: "",
  platforms: ["android"],
  technologies: ["android"],
  license: "",
  versioning: { scheme: "semver" },
  signing: { method: "none", key: "", alias: "" },
  github: { enabled: true, visibility: "private" },
  progress: { method: "both", path: "docs/progress", extra: ["screenshots"] },
  artifacts: { paths: [], outputs: ["app/build/outputs"] },
  secrets: { allow: [] },
  coverage: { reports: [] },
  deploy: [],
  recipes: {},
};
const prop = (path: string, reason: string, diff: string, exists = false) => ({
  path,
  reason,
  exists,
  content: "",
  diff,
  executable: false,
});
const plan: Plan = {
  config,
  enable_hooks: true,
  notices: [],
  proposals: [
    prop(
      "vibedeck.toml",
      "Project settings, detected from the repository",
      '@@ -0,0 +1,2 @@\n+name = "recipe-box"\n+platforms = ["android"]',
    ),
    prop(
      "justfile",
      "Adds the missing recipes: clean, secrets",
      "@@ -8,3 +8,6 @@\n test:\n     ./gradlew testDebugUnitTest\n \n+# Remove all build artifacts\n+clean:\n+    ./gradlew clean",
      true,
    ),
    prop("AGENTS.md", "Shared knowledge for all agents", "@@ -0,0 +1 @@\n+# recipe-box"),
    prop("ROADMAP.md", "Roadmap with items linked to commits", "@@ -0,0 +1 @@\n+# recipe-box - roadmap"),
  ],
};
const finding = { id: "vd-1", file: "", line: 0, commit: "aaaa12f", date: iso(-200), count: 1, fingerprint: "x" };
const report: Report = {
  commits: 194,
  seconds: 1.8,
  findings: [
    {
      ...finding,
      kind: "secret",
      rule: "github-pat",
      place: "file",
      value: "ghp_a…9Q",
      file: "scripts/deploy.sh",
      line: 12,
    },
    {
      ...finding,
      kind: "email",
      rule: "Author or committer email",
      place: "author",
      value: "ja…@example.org",
      count: 61,
    },
    {
      ...finding,
      kind: "path",
      rule: "Home directory path",
      place: "file",
      value: "/ho…e/",
      file: "docs/build.md",
      line: 4,
      count: 3,
    },
  ],
};
const agent = (id: string, name: string, command: string, path: string | null): Agent => ({
  id,
  name,
  command,
  path,
  prompt: ["{prompt}"],
  session: [],
  resume: ["--continue"],
  custom: false,
});
const activity: Activity = {
  running: { "1": 1, "2": 40 },
  runs: runs.slice(0, 2),
  claude: [
    { pid: 1, cwd: base, session: "s-1", name: "", status: "busy", started: now - 1500 },
    { pid: 2, cwd: `${base}/home-scripts`, session: "o", name: "backup-cleanup", status: "idle", started: now - 2 * H },
  ],
};
const release: ReleaseInfo = {
  version: "v0.3.0",
  remote: "x",
  dirty: false,
  pushed: true,
  github: true,
  gh: true,
  signing: "gpg",
  files: [
    { path: "target/release/bundle/deb/weather-station_0.3.0_amd64.deb", size: 14 * MB, modified: now - 2 * D },
    { path: "target/release/weather-station", size: 22 * MB, modified: now - 2 * D },
  ],
};
const tests: Tests = {
  last_test: { ...runs[4]!, exit_code: 0, commit: c[4]!.short },
  history: [52, 55, 54, 61, 66, 65, 71, 74, 73, 78, 81.7].map((p, i) => ({
    time: now - (11 - i) * 4 * D,
    commit: commit(i, "", 0).short,
    covered: p * 24,
    total: 2400,
  })),
  coverage: {
    covered: 1961,
    total: 2400,
    reports: ["target/coverage/lcov.info"],
    time: now - 2 * H,
    stale: false,
    files: [
      { path: "src-tauri/src/forecast/client.rs", covered: 96, total: 254 },
      { path: "src-tauri/src/sensor/bluetooth.rs", covered: 140, total: 262 },
      { path: "src-tauri/src/app.rs", covered: 310, total: 391 },
      { path: "src-tauri/src/store.rs", covered: 415, total: 448 },
      { path: "src-tauri/src/units.rs", covered: 120, total: 121 },
      { path: "src-tauri/src/wind.rs", covered: 88, total: 88 },
    ],
  },
};
const code =
  "/// Fetch the forecast for one place.\npub fn fetch(place: &Place) -> Result<Forecast> {\n    let reply = http::get(&place.url())?;\n    if reply.status == 429 {\n        return Err(Error::TooManyRequests);\n    }\n    parse(&reply.body)\n}\n";
const deployments: Deployment[] = [
  {
    target: { name: "Raspberry Pi", recipe: "deploy", args: "pi", url: "http://weather.example" },
    behind: 4,
    current: { ...runs[5]!, id: "d1", kind: "deploy", commit: c[2]!.short, started: now - 12 * D },
    last: { ...runs[5]!, id: "d1" },
  },
  {
    target: { name: "Demo website", recipe: "deploy", args: "demo", url: "https://demo.example" },
    behind: 0,
    current: { ...runs[5]!, id: "d2", kind: "deploy", commit: c[4]!.short, started: now - 1200 },
    last: { ...runs[5]!, id: "d2" },
  },
];
const next: NextRelease = {
  last: "v0.2.1",
  commits: [c[4]!, c[5]!, c[6]!, c[3]!],
  items: ["Fetch the forecast"],
  notes: "- Fetch the forecast\n- Draw wind direction\n",
  suggestions: ["v0.3.0", "v0.2.2", "v1.0.0"],
};
const releases: Release[] = [
  { tag: "v0.2.1", time: now - 12 * D, commit: c[2]!.short, local: true, github: "release" },
  { tag: "v0.2.0", time: now - 21 * D, commit: c[1]!.short, local: true, github: "prerelease" },
  { tag: "v0.1.0", time: now - 35 * D, commit: c[0]!.short, local: true, github: null },
];
const notes = [
  { name: "Ideas", modified: now - 900, preview: "Widgets for the lock screen" },
  { name: "Questions", modified: now - D, preview: "Which sensor works outdoors?" },
];
const terminal =
  "\x1b[1m> Show the forecast as a chart\x1b[0m\r\n\r\n\x1b[32m●\x1b[0m I'll read the roadmap and the existing chart first.\r\n\r\n\x1b[32m●\x1b[0m Read \x1b[1mui/src/Chart.svelte\x1b[0m\r\n  \x1b[2m184 lines\x1b[0m\r\n\r\n\x1b[33m*\x1b[0m Working…\r\n";
const b64 = (s: string) => btoa(String.fromCharCode(...new TextEncoder().encode(s)));

export function handle(cmd: string, a: Record<string, unknown>): unknown {
  const name = String(a.project ?? "")
    .split("/")
    .pop()!;
  switch (cmd) {
    case "overview":
      return projects;
    case "environment":
      return { home: "/home/user", vscode: true, gitleaks: true, just: true, gh: true, version: "0.1.0" };
    case "agent_list":
      return [
        agent("claude", "Claude Code", "claude", "/x"),
        agent("codex", "Codex", "codex", "/x"),
        agent("gemini", "Gemini CLI", "gemini", null),
        agent("aider", "Aider", "aider", null),
      ];
    case "activity":
      return activity;
    case "runs":
      return runs.filter((r) => (!a.project || r.project === a.project) && r.kind === a.kind);
    case "run_output":
      return { data: b64(terminal), end: 0, running: true };
    case "run_agent":
    case "run_resume":
      return { run: runs[0], paste: null };
    case "presets":
      return [
        {
          id: 1,
          name: "Review my changes",
          agent: "claude",
          args: "",
          prompt: "Review the uncommitted changes for bugs.",
        },
        { id: 2, name: "Write tests", agent: "codex", args: "", prompt: "Find untested code and add tests." },
      ];
    case "recipes":
      return recipes;
    case "recipe_show":
      return "clean:\n    cargo clean";
    case "release_info":
      return release;
    case "tests":
      return tests;
    case "coverage_source":
      return { text: code, lines: { 2: 31, 3: 31, 4: 31, 5: 0, 7: 31 } };
    case "deployments":
      return deployments;
    case "release_next":
      return next;
    case "release_list":
      return releases;
    case "disk_usage":
      return usages[name];
    case "roadmap_view":
    case "roadmap_edit":
      return roadmap;
    case "progress_list":
      return entries;
    case "git_history":
      return c.toSorted((x, y) => y.time - x.time);
    case "git_commit":
      return {
        body: "The arrows are below the curve, so that they do not hide the temperature.\n\n- One arrow every three hours\n- The length shows the speed",
        files: [
          { path: "src-tauri/src/wind.rs", added: 88, removed: 0 },
          { path: "ui/src/Chart.svelte", added: 41, removed: 12 },
          { path: "docs/images/wind.png", added: null, removed: null },
        ],
      };
    case "progress_image": {
      const p = String(a.path);
      return `data:image/svg+xml,${encodeURIComponent(p.includes("dark") ? shot("#101011", "#222224", 1.4) : shot("#e9eaee", "#ffffff", 1.9))}`;
    }
    case "instructions":
      return {
        exists: true,
        text: "# weather-station\n\nLocal weather sensor dashboard with forecasts.\n\n## Instructions\n\n- Ask before adding a dependency.\n\n## Architecture\n\nThe sensor service writes to SQLite, the dashboard only reads from it.\n",
        rules: [
          "Ask before adding a dependency.",
          "Never change the database schema without a migration and a test for it.",
          "Use metric units in the code. Convert only in the UI, with `units.rs`.",
        ],
        claude_unlinked: false,
        others: [".cursorrules"],
      };
    case "migration":
      return {
        sources: [
          { path: ".agent/MEMORY.md", kind: "knowledge", tracked: false },
          { path: "CLAUDE.md", kind: "knowledge", tracked: true },
          { path: "docs/PLAN.md", kind: "plan", tracked: true },
        ],
        prompt: "Move the plans and knowledge of this project into the standard structure.",
      };
    case "setup_plan":
      return plan;
    case "config_get":
      return null;
    case "secrets_scan":
      return report;
    case "roadmap_implement":
      return `Implement these items of ROADMAP.md, one after the other:\n\n${roadmap.milestones
        .flatMap((m) => m.items)
        .filter((i) => (a.ids as (string | null)[]).includes(i.id))
        .map((i) => `- ${i.id}: ${i.title}`)
        .join("\n")}`;
    case "roadmap_link":
      return `These commits belong to no item of ROADMAP.md yet, newest first. Link those that clearly belong to an item, and leave out the others:\n\n${roadmap.unlinked
        .map((x) => `- ${x.short}: ${x.subject}`)
        .join("\n")}`;
    case "secrets_fix":
      return "Remove the findings of the secret scan from the whole git history. Keep every commit as unchanged as possible.";
    case "note_list":
      return notes;
    case "note_read":
      return "# Widgets for the lock screen\n\n- temperature now\n- rain in the next hour\n";
    case "attachments":
      return [{ path: ".notes/attachments/20270110-101500-mockup-dark.png", size: 220 << 10, modified: now }];
    case "discover":
      return projects.map((p) => ({ path: p.path, known: p.name === "recipe-box" }));
    case "attach_data":
      return ".notes/attachments/20270110-101500-sketch.png";
    default:
      return null;
  }
}
