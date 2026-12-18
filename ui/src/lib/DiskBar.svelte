<script module lang="ts">
  export const kinds = [
    ["source", "Source"],
    ["git", "Git history"],
    ["build", "Build artifacts"],
    ["dependencies", "Dependencies"],
    ["other", "Other ignored files"],
  ] as const;
</script>

<script lang="ts">
  import type { Usage } from "./api";
  import { bytes } from "./format";
  import { tip } from "./tip";
  let { usage, max, height = 14 }: { usage: Usage; max: number; height?: number } = $props();
</script>

<div
  class="bar"
  style:height="{height}px"
  style:width="{Math.max(0.5, (usage.total / Math.max(max, 1)) * 100)}%"
  role="img"
  aria-label={kinds.map(([k, l]) => `${l} ${bytes(usage[k])}`).join(", ")}
>
  {#each kinds as [k, label] (k)}
    {#if usage[k] / Math.max(max, 1) > 0.002}<i
        style:flex-grow={usage[k]}
        style:background="var(--c-{k})"
        use:tip={`${label}: ${bytes(usage[k])}`}
      ></i>{/if}
  {/each}
</div>

<style>
  .bar {
    display: flex;
    gap: 2px;
    border-radius: 0 4px 4px 0;
    overflow: hidden;
    min-width: 3px;
  }
  i {
    flex: 1 1 0;
    min-width: 2px;
  }
  i:hover {
    filter: brightness(1.12);
  }
</style>
