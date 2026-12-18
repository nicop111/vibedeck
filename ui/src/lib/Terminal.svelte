<script module lang="ts">
  import { call, on } from "./api";

  type Chunk = { id: string; offset: number; data: string };
  const handlers = new Map<string, (c: Chunk) => void>();
  const listening = on<Chunk>("run-output", (c) => handlers.get(c.id)?.(c));
  const decode = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
</script>

<script lang="ts">
  import { FitAddon } from "@xterm/addon-fit";
  import { Terminal } from "@xterm/xterm";
  import { app } from "./state.svelte";

  let { id, visible }: { id: string; visible: boolean } = $props();
  let el: HTMLElement;
  let term: Terminal | undefined = $state.raw();
  let fit: FitAddon;
  let sending: Promise<unknown> = Promise.resolve();

  /** Keystrokes must arrive in order, so each waits for the one before. */
  function send(data: string) {
    sending = sending.then(() => call("run_write", { id, data })).catch(() => {});
  }

  const theme = $derived(
    app.dark
      ? {
          background: "#0b0b0c",
          foreground: "#e6e6e6",
          cursor: "#e6e6e6",
          cursorAccent: "#0b0b0c",
          selectionBackground: "#3a5078",
        }
      : {
          background: "#ffffff",
          foreground: "#1f1f22",
          cursor: "#1f1f22",
          cursorAccent: "#ffffff",
          selectionBackground: "#bcd2f7",
          black: "#1f1f22",
          red: "#b3261e",
          green: "#1a7330",
          yellow: "#845400",
          blue: "#1d55c0",
          magenta: "#8a35a0",
          cyan: "#0b6e7c",
          white: "#6b6b72",
          brightBlack: "#6b6b72",
          brightRed: "#c9382f",
          brightGreen: "#22803a",
          brightYellow: "#8f5f00",
          brightBlue: "#2b66d6",
          brightMagenta: "#9c45b3",
          brightCyan: "#127c8b",
          brightWhite: "#3c3c42",
        },
  );

  $effect(() => {
    let alive = true;
    const run = id;
    const waiting: Chunk[] = [];
    handlers.set(run, (c) => waiting.push(c));
    const t = new Terminal({
      fontFamily: '"JetBrains Mono Variable", monospace',
      fontSize: 13,
      lineHeight: 1.2,
      scrollback: 10000,
      minimumContrastRatio: 4.5,
    });
    fit = new FitAddon();
    t.loadAddon(fit);
    t.onData(send);
    t.onResize(({ cols, rows }) => void call("run_resize", { id: run, cols, rows }).catch(() => {}));
    t.attachCustomKeyEventHandler((e) => {
      if (!(e.ctrlKey && e.shiftKey)) return true;
      if (e.code === "KeyC") {
        if (e.type === "keydown" && t.hasSelection()) void navigator.clipboard.writeText(t.getSelection());
        e.preventDefault();
        return false;
      }
      // The browser turns this into a paste event, which the terminal handles.
      return e.code !== "KeyV";
    });
    void (async () => {
      await Promise.all([listening, document.fonts.load('13px "JetBrains Mono Variable"').catch(() => {})]);
      const s = await app.try(call<{ data: string; end: number; running: boolean }>("run_output", { id: run }));
      if (!alive) return;
      t.open(el);
      term = t;
      if (el.clientWidth) fit.fit();
      if (s) t.write(decode(s.data));
      const write = (c: Chunk) => {
        if (c.offset >= (s?.end ?? 0)) t.write(decode(c.data));
      };
      waiting.forEach(write);
      handlers.set(run, write);
    })();
    const o = new ResizeObserver(() => {
      if (t.element && el.clientWidth) fit.fit();
    });
    o.observe(el);
    return () => {
      alive = false;
      o.disconnect();
      handlers.delete(run);
      t.dispose();
    };
  });

  $effect(() => {
    if (term) term.options.theme = theme;
  });
  $effect(() => {
    if (visible) term?.focus();
  });

  /** Type text at the cursor, as if pasted. */
  export function paste(text: string) {
    term?.paste(text);
    term?.focus();
  }
</script>

<div class="term" class:hidden={!visible} bind:this={el} style:background={theme.background}></div>

<style>
  .term {
    position: absolute;
    inset: 0;
    padding: 8px 4px 4px 12px;
  }
  .hidden {
    visibility: hidden;
    pointer-events: none;
  }
</style>
