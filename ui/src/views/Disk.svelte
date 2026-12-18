<script lang="ts">
  import { call, type Usage } from "../lib/api";
  import Clean from "../lib/Clean.svelte";
  import DiskBar from "../lib/DiskBar.svelte";
  import { bytes } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Legend from "../lib/Legend.svelte";
  import { app } from "../lib/state.svelte";

  let usage = $state<Record<string, Usage>>({});
  let pending = $state(0);
  let cleaning = $state<{ project: string; usage: Usage }[] | null>(null);
  let run = 0;

  async function load(paths: string[]) {
    const mine = ++run;
    pending = paths.length;
    const queue = [...paths];
    // A few at a time: this reads every file entry on disk.
    await Promise.all(
      Array.from({ length: 3 }, async () => {
        for (let p; (p = queue.shift()) && mine === run;) {
          const u = await app.try(call<Usage>("disk_usage", { project: p }));
          if (mine !== run) return;
          if (u) usage[p] = u;
          pending--;
        }
      }),
    );
  }
  const paths = $derived(
    app.projects
      .filter((p) => p.exists)
      .map((p) => p.path)
      .join("\n"),
  );
  $effect(() => {
    if (paths) void load(paths.split("\n"));
  });

  const rows = $derived(
    Object.entries(usage)
      .map(([project, usage]) => ({ project, usage }))
      .filter((r) => paths.split("\n").includes(r.project))
      .sort((a, b) => b.usage.total - a.usage.total),
  );
  const max = $derived(rows[0]?.usage.total ?? 1);
  const sum = $derived(rows.reduce((s, r) => s + r.usage.total, 0));
  const free = (u: Usage) => u.artifacts.filter((a) => !a.blocked).reduce((s, a) => s + a.size, 0);
  const cleanable = $derived(rows.reduce((s, r) => s + free(r.usage), 0));
</script>

<div class="page stack">
  <header class="row">
    <h1 class="grow">Disk usage</h1>
    {#if pending > 0}<span class="muted" aria-live="polite">Measuring, {pending} left</span>{/if}
    <button onclick={() => load(paths.split("\n"))} disabled={pending > 0}><Icon name="repeat" />Measure again</button>
    <button class="primary" disabled={!cleanable} onclick={() => (cleaning = rows.filter((r) => free(r.usage)))}>
      <Icon name="trash" />Clean all projects
    </button>
  </header>
  {#if rows.length}
    <p>
      <strong>{bytes(sum)}</strong> in total, <strong>{bytes(cleanable)}</strong> of it can be rebuilt or installed again.
    </p>
    <Legend />
    <div class="panel">
      <table>
        <thead>
          <tr>
            <th>Project</th><th class="wide">Usage</th><th class="num">Total</th><th class="num">Can be cleaned</th><th
            ></th>
          </tr>
        </thead>
        <tbody>
          {#each rows as r (r.project)}
            <tr>
              <td>
                <button class="link" onclick={() => app.go("project", r.project, "disk")}>{app.name(r.project)}</button>
              </td>
              <td><DiskBar usage={r.usage} {max} /></td>
              <td class="num">{bytes(r.usage.total)}</td>
              <td class="num">{free(r.usage) ? bytes(free(r.usage)) : "-"}</td>
              <td class="num">
                <button class="small" disabled={!free(r.usage)} onclick={() => (cleaning = [r])}>Clean</button>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if app.loaded && !app.projects.length}<div class="panel empty">
      <p>Add projects to see how much space they use.</p>
    </div>{/if}
</div>

{#if cleaning}
  <Clean
    targets={cleaning}
    onclose={() => {
      const p = cleaning!.map((c) => c.project);
      cleaning = null;
      void load(p);
    }}
  />
{/if}

<style>
  .wide {
    width: 50%;
  }
</style>
