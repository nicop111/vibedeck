<script lang="ts">
  import { call, type CoverageFile, type CoverageSource, type Recipes, type Tests } from "../lib/api";
  import { ago, plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  import Trend from "../lib/Trend.svelte";

  let { project }: { project: string } = $props();
  let data = $state<Tests | null>(null);
  let error = $state("");
  let recipes = $state<Recipes | null>(null);
  let search = $state("");
  let shown = $state(30);
  let source = $state<{ file: CoverageFile; data: CoverageSource } | null>(null);

  $effect(() => {
    void app.version;
    call<Tests>("tests", { project })
      .then((t) => {
        data = t;
        error = "";
      })
      .catch((e) => (error = String(e)));
    call<Recipes>("recipes", { project })
      .then((r) => (recipes = r))
      .catch(() => {});
  });
  const recipe = (name: string) => recipes?.standard.find((s) => s.name === name)?.recipe;
  const running = (name?: string | null) => app.runsIn(project).find((r) => r.kind === "build" && r.what === name);
  const pct = (f: { covered: number; total: number }) => (f.total ? (f.covered / f.total) * 100 : 100);
  const c = $derived(data?.coverage ?? null);
  const files = $derived((c?.files ?? []).filter((f) => f.path.toLowerCase().includes(search.toLowerCase())));

  async function start(name: string) {
    const r = recipe(name)!;
    const now = running(r);
    if (now) app.show(now, true);
    else await app.launch("run_recipe", { project, recipe: r, args: "" });
  }
  async function open(file: CoverageFile) {
    const d = await app.try(call<CoverageSource>("coverage_source", { project, path: file.path }));
    if (d) source = { file, data: d };
  }
  function firstGap(n: HTMLElement) {
    n.querySelector(".miss")?.scrollIntoView({ block: "center" });
  }
</script>

<div class="row wrap">
  <div class="grow">
    {#if data?.last_test}
      {@const t = data.last_test}
      {#if running(t.what)}Tests are running.
      {:else}<span class={t.exit_code === 0 ? "good" : "bad"}>
          <Icon name={t.exit_code === 0 ? "check" : "x"} /> Tests {t.exit_code === 0 ? "passed" : "failed"}
        </span> <span class="muted">{ago(t.started)} on <code>{t.commit}</code></span>
        <button class="link" onclick={() => app.show(t, false)}>Output</button>{/if}
    {:else if data}<span class="muted">Tests have not run here yet.</span>{/if}
  </div>
  {#if recipe("test")}<button onclick={() => start("test")}>
      <Icon name="play" size={14} />{running(recipe("test")) ? "Show tests" : "Run tests"}
    </button>{/if}
  {#if recipe("coverage")}<button class="primary" onclick={() => start("coverage")}>
      <Icon name="check" />{running(recipe("coverage")) ? "Show output" : "Measure coverage"}
    </button>{/if}
</div>

{#if error}<p class="notice bad">{error}</p>{/if}
{#if recipes && !recipe("coverage")}
  <div class="notice row">
    <span class="grow">
      This project has no <code>coverage</code> command. The setup can add one for the detected technologies, or map an existing
      one.
    </span><button class="small" onclick={() => (app.tab = "setup")}>Go to setup</button>
  </div>
{/if}

{#if c}
  <div class="panel pad top">
    <div>
      <div class="hero">{pct(c).toFixed(1)}%</div>
      <p class="muted small-text">
        {c.covered.toLocaleString()} of {c.total.toLocaleString()} lines covered, measured {ago(c.time)}
      </p>
      {#if c.stale}<p class="warn small-text">
          <Icon name="warn" size={13} /> There are newer commits. Measure again.
        </p>{/if}
    </div>
    {#if data!.history.length > 1}<Trend points={data!.history} />{:else}<p class="muted small-text trendless">
        The trend appears after the second measurement.
      </p>{/if}
  </div>
  <div class="row">
    <h2 class="grow">Files with the most uncovered lines</h2>
    <input class="search" type="search" aria-label="Search files" placeholder="Search" bind:value={search} />
  </div>
  <div class="panel">
    <table>
      <thead>
        <tr><th>File</th><th class="meter">Covered</th><th class="num"></th><th class="num">Uncovered lines</th></tr>
      </thead>
      <tbody>
        {#each files.slice(0, shown) as f (f.path)}
          <tr>
            <td class="path"><button class="link mono ellipsis" onclick={() => open(f)}>{f.path}</button></td>
            <td><div class="bar"><i style:width="{pct(f)}%"></i></div></td><td class="num">{Math.floor(pct(f))}%</td><td
              class="num"
            >
              {f.total - f.covered}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if files.length > shown}<button onclick={() => (shown += 50)}>Show more of {files.length}</button>{/if}
{:else if data && recipe("coverage")}
  <div class="panel empty">
    <h2>No coverage report yet</h2>
    <p>Measure it to see which lines your tests reach. Reports in LCOV, Cobertura and JaCoCo format are read.</p>
  </div>
{/if}

{#if source}
  {@const s = source}
  <Modal title={s.file.path} width={1100} onclose={() => (source = null)}>
    <p class="muted small-text legend">
      <span class="mark">!</span>
      {plural(s.file.total - s.file.covered, "line")} never ran in a test. The number on the left counts how often a line
      ran.
    </p>
    <div class="code" use:firstGap>
      {#each s.data.text.split("\n") as l, i (i)}
        {@const n = s.data.lines[i + 1]}
        <div class:hit={n! > 0} class:miss={n === 0}>
          <span class="count">{n === undefined ? "" : n === 0 ? "!" : n > 9999 ? "9999+" : n}</span><span class="no">
            {i + 1}
          </span><span>{l || " "}</span>
        </div>
      {/each}
    </div>
    {#snippet footer()}
      <button
        onclick={() => {
          app.starting = {
            project,
            title: `Tests for ${s.file.path.split("/").pop()}`,
            prompt: `Write tests for the uncovered lines in ${s.file.path}. Uncovered lines: ${Object.entries(
              s.data.lines,
            )
              .filter(([, n]) => n === 0)
              .map(([l]) => l)
              .slice(0, 200)
              .join(
                ", ",
              )}.\nTest behaviour that matters, not only lines. Then run the coverage command and check the result.`,
          };
          source = null;
        }}
      >
        <Icon name="agent" />Let an agent write tests
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .top {
    display: grid;
    grid-template-columns: 230px minmax(0, 1fr);
    gap: 24px;
    align-items: center;
  }
  .hero {
    font-size: 40px;
    font-weight: 650;
    letter-spacing: -0.03em;
    line-height: 1.2;
  }
  .trendless {
    justify-self: center;
  }
  .search {
    max-width: 220px;
  }
  .path {
    max-width: 0;
    width: 60%;
  }
  .path button {
    display: block;
    max-width: 100%;
  }
  .meter {
    width: 20%;
  }
  .bar {
    height: 8px;
    border-radius: 4px;
    background: var(--line);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--c-source);
  }
  .legend {
    margin-bottom: 8px;
  }
  .mark,
  .miss .count {
    color: var(--bad);
    font-weight: 700;
  }
  .code {
    font: 12.5px/1.6 var(--mono);
    border: 1px solid var(--line);
    border-radius: 8px;
    overflow: auto;
    max-height: 66vh;
    white-space: pre;
    tab-size: 4;
  }
  .code div {
    display: flex;
    min-width: max-content;
  }
  .code div.miss {
    background: var(--bad-soft);
  }
  .code div.hit .count {
    color: var(--good);
  }
  .count {
    width: 52px;
    text-align: right;
    padding-right: 8px;
    flex: none;
  }
  .no {
    width: 46px;
    text-align: right;
    padding-right: 14px;
    color: var(--ink-2);
    flex: none;
    user-select: none;
  }
  @media (max-width: 900px) {
    .top {
      grid-template-columns: 1fr;
    }
  }
</style>
