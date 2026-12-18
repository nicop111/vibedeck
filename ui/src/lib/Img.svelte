<script module lang="ts">
  const cache = new Map<string, Promise<string>>();
</script>

<script lang="ts">
  import { call } from "./api";
  let { project, path, alt = "" }: { project: string; path: string; alt?: string } = $props();
  let src = $state("");
  let failed = $state("");
  let el: HTMLElement;

  // Load when it scrolls into view.
  $effect(() => {
    const key = `${project}\n${path}`;
    src = "";
    failed = "";
    const o = new IntersectionObserver(
      async ([e]) => {
        if (!e?.isIntersecting) return;
        o.disconnect();
        if (!cache.has(key)) {
          if (cache.size > 80) cache.delete(cache.keys().next().value!);
          cache.set(key, call<string>("progress_image", { project, path }));
        }
        try {
          src = await cache.get(key)!;
        } catch (x) {
          cache.delete(key);
          failed = String(x);
        }
      },
      { rootMargin: "300px" },
    );
    o.observe(el);
    return () => o.disconnect();
  });
</script>

<span bind:this={el}>
  {#if src}<img {src} {alt} draggable="false" />{:else if failed}<em class="muted small-text">{failed}</em>{/if}
</span>

<style>
  span {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    min-height: 40px;
  }
  img {
    display: block;
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
</style>
