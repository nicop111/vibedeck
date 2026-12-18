<script lang="ts">
  import { call, type Config, type Plan, type Project } from "../lib/api";
  import ConfigForm from "../lib/ConfigForm.svelte";
  import Diff from "../lib/Diff.svelte";
  import { plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import { app } from "../lib/state.svelte";
  let { project, onremove }: { project: Project; onremove: () => void } = $props();
  let config = $state<Config | null>(null);
  let exists = $state(false);
  let plan = $state<Plan | null>(null);
  let chosen = $state<string[]>([]);
  let open = $state("");
  let dirty = $state(false);
  let hooks = $state(true);
  let busy = $state(false);

  async function load(withConfig: Config | null = null) {
    const p = await app.try(call<Plan>("setup_plan", { project: project.path, config: withConfig }));
    if (!p) return;
    plan = p;
    chosen = p.proposals.map((x) => x.path);
    if (!withConfig) config = p.config;
    dirty = false;
  }
  async function init() {
    exists = !!(await app.try(call<Config | null>("config_get", { project: project.path })));
    await load();
  }
  $effect(() => void init());
  const plain = () => $state.snapshot(config) as Config;

  async function save() {
    if ((await app.try(call("config_save", { project: project.path, config: plain() }))) === undefined) return;
    app.toast("Settings saved");
    await app.refresh();
    await load();
  }
  async function apply() {
    busy = true;
    const accepted = Object.fromEntries(
      plan!.proposals.filter((p) => chosen.includes(p.path)).map((p) => [p.path, p.diff]),
    );
    const r = await app.try(
      call<string[]>("setup_apply", { project: project.path, config: exists ? null : plain(), accepted, hooks }),
    );
    busy = false;
    if (r) app.toast(`${plural(r.length, "file")} written. Review and commit them when you are ready.`);
    await app.refresh();
    await init();
  }
</script>

<div class="checks panel pad">
  {#each project.checks as c (c.name)}<div class="row">
      <span class={c.ok ? "good" : "warn"}><Icon name={c.ok ? "check" : "warn"} /></span><span>
        {c.name}
      </span>{#if !c.ok}<span class="muted small-text">{c.hint}</span>{/if}
    </div>{/each}
</div>
{#if project.config_error}<p class="notice bad">{project.config_error}</p>{/if}

{#if config}
  <section class="stack tight">
    <h2>{exists ? "Project settings" : "Detected settings"}</h2>
    {#if !exists}<p class="muted small-text">Found in the repository. Correct them before you create the files.</p>{/if}
    <div class="panel pad stack" oninput={() => (dirty = true)} onchange={() => (dirty = true)}>
      <ConfigForm bind:config />
      <div class="row">
        <span class="grow"></span>{#if exists}<button class="primary" disabled={!dirty} onclick={save}>
            Save settings
          </button>{:else}<button disabled={!dirty} onclick={() => load(plain())}>Update the files below</button>{/if}
      </div>
    </div>
  </section>
{/if}

{#if plan}
  {#each plan.notices as n (n)}<p class="notice">{n}</p>{/each}
  {#if plan.proposals.length || (plan.enable_hooks && !project.checks.at(-1)?.ok)}
    <section class="stack tight">
      <h2>Files to add</h2>
      <p class="muted small-text">
        Nothing is written until you confirm. Existing text is never changed, only added to.
      </p>
      <div class="panel">
        {#each plan.proposals as p (p.path)}
          <div class="prop">
            <div class="row">
              <input
                type="checkbox"
                aria-label="Write {p.path}"
                checked={chosen.includes(p.path)}
                onchange={() =>
                  (chosen = chosen.includes(p.path) ? chosen.filter((c) => c !== p.path) : [...chosen, p.path])}
              />
              <button
                class="plain grow name"
                aria-expanded={open === p.path}
                onclick={() => (open = open === p.path ? "" : p.path)}
              >
                <code>{p.path}</code><span class="muted small-text grow ellipsis">{p.reason}</span><span class="chip">
                  {p.exists ? "extend" : "new"}
                </span>
              </button>
            </div>
            {#if open === p.path}<Diff diff={p.diff} />{/if}
          </div>
        {/each}
      </div>
      <div class="row wrap">
        {#if plan.enable_hooks}<label class="check">
            <input type="checkbox" bind:checked={hooks} />Enable the git hooks in this repository
          </label>{/if}<span class="grow"></span>
        <button class="primary" disabled={busy || dirty || (!chosen.length && !plan.enable_hooks)} onclick={apply}>
          Write {plural(chosen.length, "file")}
        </button>
      </div>
    </section>
  {:else}<p class="notice"><span class="good">Complete.</span> This project has every standard file.</p>{/if}
{/if}
<div class="row"><span class="grow"></span><button class="danger" onclick={onremove}>Remove from vibedeck</button></div>

<style>
  .checks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 8px;
  }
  .prop {
    padding: 5px 12px;
    border-bottom: 1px solid var(--line);
  }
  .prop:last-child {
    border: 0;
  }
  .name {
    justify-content: flex-start;
    text-align: left;
    font-weight: 450;
    min-width: 0;
  }
</style>
