<script lang="ts">
  import { call, type Usage } from "../lib/api";
  import Clean from "../lib/Clean.svelte";
  import DiskBar, { kinds } from "../lib/DiskBar.svelte";
  import { bytes } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Legend from "../lib/Legend.svelte";
  import { app } from "../lib/state.svelte";
  let { project }: { project: string } = $props();
  let usage = $state<Usage | null>(null);
  let cleaning = $state(false);
  async function load() {
    usage = (await app.try(call<Usage>("disk_usage", { project }))) ?? null;
  }
  $effect(() => void load());
  const rows = $derived(
    usage ? [...usage.artifacts, ...usage.others].sort((a, b) => b.size - a.size).slice(0, 60) : [],
  );
  const names: Record<string, string> = {
    build: "Build artifact",
    dependencies: "Dependencies",
    other: "Other ignored file",
  };
</script>

{#if !usage}<p class="muted">Measuring…</p>
{:else}
  <div class="panel pad stack">
    <div class="row">
      <h2 class="grow">{bytes(usage.total)}</h2>
      <button class="primary" disabled={!usage.artifacts.some((a) => !a.blocked)} onclick={() => (cleaning = true)}>
        <Icon name="trash" />Clean build artifacts
      </button>
    </div>
    <DiskBar {usage} max={usage.total} height={22} />
    <Legend />
    <dl>
      {#each kinds as [k, l] (k)}<div>
          <dt class="muted small-text">{l}</dt>
          <dd>{bytes(usage[k])}</dd>
        </div>{/each}
    </dl>
  </div>
  {#if rows.length}
    <div class="panel">
      <table>
        <thead><tr><th>Ignored by git</th><th>Kind</th><th class="num">Size</th></tr></thead><tbody>
          {#each rows as a (a.path)}<tr>
              <td class="mono">{a.path}</td><td class="muted">
                {names[a.kind]}{a.blocked ? `, kept: ${a.blocked.split(": ").pop()}` : ""}
              </td><td class="num">{bytes(a.size)}</td>
            </tr>{/each}
        </tbody>
      </table>
    </div>
    <p class="muted small-text">
      Files marked as "other" may be data or settings that cannot be recreated, so they are never cleaned. If a folder
      can be rebuilt, add it in Setup.
    </p>
  {/if}
{/if}
{#if cleaning && usage}<Clean
    targets={[{ project, usage }]}
    onclose={() => {
      cleaning = false;
      void load();
    }}
  />{/if}

<style>
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 28px;
    margin: 0;
  }
  dd {
    margin: 0;
    font-weight: 600;
  }
</style>
