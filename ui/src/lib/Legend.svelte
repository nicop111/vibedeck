<script lang="ts">
  import { kinds } from "./DiskBar.svelte";
</script>

<div class="row wrap small-text">
  {#each kinds as [k, label] (k)}<span class="row"><i style:background="var(--c-{k})"></i>{label}</span>{/each}
</div>

<style>
  div {
    gap: 4px 16px;
    color: var(--ink-2);
  }
  i {
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  span {
    gap: 6px;
  }
</style>
