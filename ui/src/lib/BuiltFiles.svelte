<script lang="ts">
  import { call, type ReleaseInfo } from "./api";
  import { ago, bytes } from "./format";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  let { project, info, chosen = $bindable() }: { project: string; info: ReleaseInfo; chosen?: string[] } = $props();
  const folder = (p: string) => p.replace(/\/?[^/]+$/, "");
</script>

{#if info.files.length}
  <div class="panel files">
    {#each info.files as f (f.path)}
      <div class="row">
        {#if chosen}
          <label class="check grow">
            <input
              type="checkbox"
              checked={chosen.includes(f.path)}
              onchange={() =>
                (chosen = chosen!.includes(f.path) ? chosen!.filter((c) => c !== f.path) : [...chosen!, f.path])}
            /><span class="mono ellipsis">{f.path}</span>
          </label>
        {:else}<span class="mono ellipsis grow">{f.path}</span>{/if}
        <span class="num">{bytes(f.size)}</span><span class="muted small-text when">{ago(f.modified)}</span>
        <button
          class="plain small icon"
          aria-label="Open folder of {f.path}"
          onclick={() => app.try(call("project_open", { project, target: "folder", path: folder(f.path) }))}
        >
          <Icon name="folder" size={14} />
        </button>
      </div>
    {/each}
  </div>
{:else}<p class="muted">Nothing built yet.</p>{/if}

<style>
  .files {
    max-height: 280px;
    overflow: auto;
  }
  .files .row {
    padding: 6px 10px 6px 14px;
    border-bottom: 1px solid var(--line);
  }
  .files .row:last-child {
    border: 0;
  }
  label {
    min-width: 0;
  }
  .when {
    width: 110px;
    text-align: right;
  }
</style>
