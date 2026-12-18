<script lang="ts">
  let { diff }: { diff: string } = $props();
  const lines = $derived(diff.split("\n").filter((l) => l !== "" && !l.startsWith("\\ No newline")));
</script>

<pre>{#each lines as l, i (i)}<span class:add={l[0] === "+"} class:del={l[0] === "-"} class:hunk={l.startsWith("@@")}
      >{l}
</span>{/each}</pre>

<style>
  pre {
    padding: 8px 0;
    background: var(--sunken);
    border-radius: 6px;
    max-height: 420px;
    overflow: auto;
    font-size: 12px;
    line-height: 1.55;
  }
  span {
    display: block;
    padding: 0 12px;
    min-height: 1.55em;
  }
  .add {
    background: color-mix(in srgb, var(--good-fill) 16%, transparent);
  }
  .del {
    background: color-mix(in srgb, var(--bad) 16%, transparent);
  }
  .hunk {
    color: var(--ink-2);
  }
</style>
