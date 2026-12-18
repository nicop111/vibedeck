<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  let {
    title,
    width = 560,
    onclose,
    children,
    footer,
  }: { title: string; width?: number; onclose: () => void; children: Snippet; footer?: Snippet } = $props();
  let el: HTMLDialogElement;
  $effect(() => {
    el.showModal();
    return () => el.close();
  });
</script>

<dialog
  bind:this={el}
  style:width="min({width}px, 94vw)"
  aria-label={title}
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <header class="row">
    <h2 class="grow">{title}</h2>
    <button class="plain icon" onclick={onclose} aria-label="Close"><Icon name="x" /></button>
  </header>
  <div class="body">{@render children()}</div>
  {#if footer}<footer class="row">{@render footer()}</footer>{/if}
</dialog>

<style>
  dialog {
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
    color: var(--ink);
    box-shadow: var(--shadow);
    max-height: 92vh;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }
  header {
    padding: 12px 12px 12px 18px;
  }
  .body {
    padding: 4px 18px 18px;
    overflow: auto;
  }
  footer {
    padding: 12px 18px;
    border-top: 1px solid var(--line);
    justify-content: flex-end;
  }
</style>
