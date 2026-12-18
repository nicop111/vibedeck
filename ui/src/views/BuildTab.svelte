<script lang="ts">
  import BuiltFiles from "../lib/BuiltFiles.svelte";
  import { call, type Recipe, type Recipes, type ReleaseInfo, type Run } from "../lib/api";
  import { ago, duration } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  let { project }: { project: string } = $props();
  let recipes = $state<Recipes | null>(null);
  let error = $state("");
  let runs = $state<Run[]>([]);
  let release = $state<ReleaseInfo | null>(null);
  let params = $state<{ recipe: Recipe; values: string[] } | null>(null);

  $effect(() => {
    void app.version;
    void app.activity.runs.length;
    call<Recipes>("recipes", { project })
      .then((r) => {
        recipes = r;
        error = "";
      })
      .catch((e) => (error = String(e)));
    void app.try(call<Run[]>("runs", { project, kind: "build" })).then((r) => r && (runs = r));
    void app.try(call<ReleaseInfo>("release_info", { project })).then((r) => r && (release = r));
  });
  const main = ["build", "release", "run", "format", "lint", "clean"];
  const running = (name: string) => app.runsIn(project).find((r) => r.kind === "build" && r.what === name);
  const quote = (s: string) => `'${s.replaceAll("'", `'\\''`)}'`;

  async function start(r: Recipe) {
    const now = running(r.name);
    if (now) return app.show(now, true);
    if (r.params.length) params = { recipe: r, values: r.params.map((p) => p.default) };
    else if (r.name === recipes?.standard.find((s) => s.name === "clean")?.recipe) {
      const code = await app.try(call<string>("recipe_show", { project, recipe: r.name }));
      if (
        code &&
        (await app.confirm({
          title: `Run just ${r.name}?`,
          body: "This deletes build output:",
          code,
          action: "Run",
          danger: true,
        }))
      )
        await app.launch("run_recipe", { project, recipe: r.name, args: "" });
    } else await app.launch("run_recipe", { project, recipe: r.name, args: "" });
  }
  async function startWith() {
    const { recipe, values } = params!;
    // Later empty values are left out, so that the defaults apply.
    const last = values.findLastIndex((v, i) => v !== recipe.params[i]!.default) + 1;
    const need = recipe.params.filter((p) => p.required).length;
    params = null;
    await app.launch("run_recipe", {
      project,
      recipe: recipe.name,
      args: values.slice(0, Math.max(last, need)).map(quote).join(" "),
    });
  }
</script>

{#if error}<p class="notice bad">The justfile could not be read: {error}</p>{/if}
{#if recipes && !recipes.all.length}
  <div class="panel empty">
    <h2>No justfile yet</h2>
    <p>The setup creates one with commands to build, test and clean.</p>
    <button class="primary" onclick={() => (app.tab = "setup")}>Go to setup</button>
  </div>
{:else if recipes}
  <div class="main">
    {#each main as name (name)}
      {@const s = recipes.standard.find((s) => s.name === name)}
      {@const r = recipes.all.find((r) => r.name === s?.recipe)}
      {#if r}
        {@const on = !!running(r.name)}
        <button class="big panel" class:primary={name === "build"} onclick={() => start(r)}>
          <span class="row">
            <Icon
              name={on
                ? "terminal"
                : name === "clean"
                  ? "trash"
                  : name === "build" || name === "release"
                    ? "hammer"
                    : "play"}
            /><strong>{name[0]!.toUpperCase() + name.slice(1)}</strong>
          </span>
          <span class="small-text sub">{on ? "Running, show output" : r.doc || `just ${r.name}`}</span>
        </button>
      {/if}
    {/each}
  </div>

  <details class="panel">
    <summary>All commands ({recipes.all.length})</summary>
    <div class="all">
      {#each recipes.all as r (r.name)}
        <div class="row">
          <code>{r.name}</code><span class="grow muted small-text ellipsis">{r.doc}</span><button
            class="small"
            onclick={() => start(r)}
          >
            {running(r.name) ? "Show" : "Run"}
          </button>
        </div>{/each}
    </div>
  </details>
{/if}

{#if release}
  <section class="stack tight">
    <div class="row wrap">
      <h2 class="grow">Finished builds</h2>
      {#if release.version}<span class="muted">
          Version <code>{release.version}</code>{release.dirty ? " with uncommitted changes" : ""}
        </span>{/if}<button class="small" onclick={() => (app.tab = "releases")}>Sign or publish</button>
    </div>
    <BuiltFiles {project} info={release} />
  </section>
{/if}

<section class="stack tight">
  <h2>History</h2>
  {#if runs.length}
    <div class="panel">
      <table>
        <tbody>
          {#each runs as r (r.id)}
            {@const on = app.activity.running[r.id] !== undefined}
            <tr>
              <td class="mark">
                {#if on}<i class="dot pulse"></i>{:else if r.exit_code === 0}<span class="good">
                    <Icon name="check" size={14} />
                  </span>{:else}<span class="bad"><Icon name="x" size={14} /></span>{/if}
              </td>
              <td>{r.title} <span class="mono muted">{r.args}</span></td><td class="mono muted">{r.commit}</td><td
                class="muted"
              >
                {on
                  ? "running"
                  : r.exit_code === 0
                    ? "succeeded"
                    : r.exit_code === null
                      ? "stopped"
                      : `failed (${r.exit_code})`}
              </td>
              <td class="num muted">{r.ended !== null ? duration(r.ended - r.started) : ""}</td><td class="muted num">
                {ago(r.started)}
              </td>
              <td class="num"><button class="small" onclick={() => app.show(r, on)}>Output</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}<p class="muted">No builds yet.</p>{/if}
</section>

{#if params}
  <Modal title="Run {params.recipe.name}" width={460} onclose={() => (params = null)}>
    <div class="stack">
      {#if params.recipe.doc}<p class="muted">{params.recipe.doc}</p>{/if}
      {#each params.recipe.params as p, i (p.name)}<label class="field">
          <span>{p.name}{p.required ? "" : " (optional)"}</span><input class="mono" bind:value={params.values[i]} />
        </label>{/each}
    </div>
    {#snippet footer()}<button onclick={() => (params = null)}>Cancel</button><button
        class="primary"
        disabled={params!.recipe.params.some((p, i) => p.required && !params!.values[i])}
        onclick={startWith}
      >
        Run
      </button>{/snippet}
  </Modal>
{/if}

<style>
  .main {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
    gap: 10px;
  }
  .big {
    display: grid;
    justify-items: start;
    justify-content: start;
    gap: 4px;
    padding: 12px 14px;
    text-align: left;
    white-space: normal;
    align-content: start;
  }
  .sub {
    font-weight: 400;
    opacity: 0.8;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  summary {
    padding: 10px 14px;
    cursor: pointer;
    font-weight: 550;
  }
  .all {
    border-top: 1px solid var(--line);
    max-height: 340px;
    overflow: auto;
  }
  .all .row {
    padding: 6px 10px 6px 14px;
    border-bottom: 1px solid var(--line);
  }
  .mark {
    width: 20px;
  }
  .dot {
    display: block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--good-fill);
  }
</style>
