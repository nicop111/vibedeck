<script lang="ts">
  import Attach from "./Attach.svelte";
  import { call } from "./api";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import Terminal from "./Terminal.svelte";

  let views = $state<Record<string, Terminal | undefined>>({});
  const active = $derived(app.terms.find((t) => t.run.id === app.term));

  async function close(id: string) {
    const t = app.terms.find((t) => t.run.id === id);
    if (t?.running) {
      const ok = await app.confirm({
        title: `Stop "${t.run.title}"?`,
        body:
          t.run.kind === "agent"
            ? "The agent ends. You can resume or repeat the session later."
            : "The command is still running.",
        action: "Stop",
        danger: true,
      });
      if (!ok) return;
      await app.try(call("run_stop", { id }));
    }
    app.closeTerm(id);
  }
  function resize(e: PointerEvent) {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const start = e.clientY,
      h = app.dock.height;
    const move = (m: PointerEvent) =>
      (app.dock.height = Math.max(140, Math.min(innerHeight - 160, h + start - m.clientY)));
    el.addEventListener("pointermove", move);
    el.addEventListener("lostpointercapture", () => el.removeEventListener("pointermove", move), { once: true });
  }
</script>

{#if app.terms.length}
  <section
    class:max={app.dock.max}
    style:height={!app.dock.open ? "auto" : app.dock.max ? "100%" : `${app.dock.height}px`}
    aria-label="Terminals"
  >
    {#if app.dock.open && !app.dock.max}<div class="grip" onpointerdown={resize} aria-hidden="true"></div>{/if}
    <header class="row">
      <div class="tabs" role="tablist">
        {#each app.terms as t (t.run.id)}
          <div class="tab" class:on={t.run.id === app.term && app.dock.open}>
            <button
              class="plain small"
              role="tab"
              aria-selected={t.run.id === app.term}
              onclick={() => {
                app.term = t.run.id;
                app.dock.open = true;
              }}
            >
              {#if t.running}<i class="dot live" class:pulse={app.status(t.run) === "working"}></i>
              {:else if t.code === 0}<span class="good"><Icon name="check" size={13} /></span>
              {:else}<span class="bad"><Icon name="x" size={13} /></span>{/if}
              <span class="ellipsis">{t.run.title}</span><span class="muted ellipsis proj">
                {app.name(t.run.project)}
              </span>
            </button>
            <button class="plain small icon" aria-label="Close {t.run.title}" onclick={() => close(t.run.id)}>
              <Icon name="x" size={13} />
            </button>
          </div>
        {/each}
      </div>
      {#if active?.running && active.run.kind === "agent" && app.dock.open}
        <Attach
          small
          project={active.run.project}
          active={!app.starting}
          onfiles={(f) => views[app.term]?.paste(`${f.join(" ")} `)}
        />
      {:else if active && !active.running && active.run.kind === "agent" && app.dock.open}
        <button class="small" onclick={() => app.launch("run_resume", { id: active.run.id })}>
          <Icon name="play" size={13} />Resume
        </button>
      {/if}
      {#if app.dock.open}
        <button
          class="plain small icon"
          aria-label={app.dock.max ? "Restore size" : "Maximise"}
          onclick={() => (app.dock.max = !app.dock.max)}
        >
          <Icon name="max" size={14} />
        </button>
      {/if}
      <button
        class="plain small icon"
        aria-label={app.dock.open ? "Hide terminals" : "Show terminals"}
        onclick={() => {
          app.dock.open = !app.dock.open;
          app.dock.max = false;
        }}
      >
        <span class:flip={!app.dock.open}><Icon name="down" size={15} /></span>
      </button>
    </header>
    {#if active?.paste && app.dock.open}
      <div class="notice row">
        <span class="grow">This agent cannot take a prompt when it starts. Insert it once it is ready.</span>
        <button
          class="small primary"
          onclick={() => {
            views[app.term]?.paste(active.paste!);
            active.paste = null;
          }}
        >
          Insert prompt
        </button>
        <button class="small" onclick={() => (active.paste = null)}>Dismiss</button>
      </div>
    {/if}
    <div class="area" class:closed={!app.dock.open}>
      {#each app.terms as t (`${t.run.id} ${t.key}`)}
        <Terminal id={t.run.id} visible={app.dock.open && t.run.id === app.term} bind:this={views[t.run.id]} />
      {/each}
    </div>
  </section>
{/if}

<style>
  section {
    position: relative;
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--line);
    background: var(--surface);
    flex: none;
  }
  section.max {
    position: absolute;
    inset: 0;
    z-index: 5;
    border: 0;
  }
  .grip {
    position: absolute;
    top: -4px;
    left: 0;
    right: 0;
    height: 8px;
    cursor: ns-resize;
    z-index: 2;
  }
  header {
    padding: 5px 8px;
    border-bottom: 1px solid var(--line);
    gap: 4px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    flex: 1;
    min-width: 0;
    overflow-x: auto;
  }
  .tab {
    display: flex;
    align-items: center;
    border-radius: 7px;
    min-width: 0;
    flex: 0 1 270px;
  }
  .tab.on {
    background: var(--sunken);
  }
  .tab button:first-child {
    min-width: 0;
    flex: 1;
    justify-content: flex-start;
    padding-right: 2px;
  }
  .proj {
    font-weight: 400;
    flex: 0 2 auto;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--good-fill);
    flex: none;
  }
  .area {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .area.closed {
    display: none;
  }
  .notice {
    margin: 8px;
  }
  .flip {
    display: grid;
    transform: rotate(180deg);
  }
</style>
