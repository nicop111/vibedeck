<script lang="ts">
  import { onMount } from "svelte";
  import { call } from "./lib/api";
  import Dock from "./lib/Dock.svelte";
  import { plural } from "./lib/format";
  import Icon, { type IconName } from "./lib/Icon.svelte";
  import Modal from "./lib/Modal.svelte";
  import StartAgent from "./lib/StartAgent.svelte";
  import { app, type Page } from "./lib/state.svelte";
  import Agents from "./views/Agents.svelte";
  import Disk from "./views/Disk.svelte";
  import Import from "./views/Import.svelte";
  import NewProject from "./views/NewProject.svelte";
  import Overview from "./views/Overview.svelte";
  import Project from "./views/Project.svelte";
  import Settings from "./views/Settings.svelte";

  onMount(() => void app.init());
  const nav: [Page, IconName, string][] = [
    ["overview", "grid", "Overview"],
    ["agents", "agent", "Agents"],
    ["disk", "disk", "Disk usage"],
    ["settings", "settings", "Settings"],
  ];
  const count = $derived(app.activity.runs.filter((r) => r.kind === "agent").length + app.outside.length);
  let stopping = $state(false);
  let answer = $state("");
  $effect(() => {
    answer = app.question?.input ?? "";
  });
  function finish(v: string | null) {
    const q = app.question;
    app.question = null;
    q?.done(v);
  }
  const focus = (n: HTMLInputElement) => {
    n.focus();
    n.select();
  };
</script>

<div class="shell">
  <nav aria-label="Main">
    <div class="brand">vibedeck</div>
    {#each nav as [p, icon, label] (p)}
      <button
        class="plain"
        class:on={app.page === p}
        aria-current={app.page === p ? "page" : undefined}
        onclick={() => app.go(p)}
      >
        <Icon name={icon} /><span class="grow">{label}</span>
        {#if p === "agents" && count}<span class="count" aria-label="{count} running">{count}</span>{/if}
      </button>
    {/each}
    <div class="head row">
      <span class="grow">Projects</span>
      <button class="plain small icon" aria-label="Import projects" onclick={() => app.go("import")}>
        <Icon name="import" size={15} />
      </button>
      <button class="plain small icon" aria-label="New project" onclick={() => app.go("new")}>
        <Icon name="plus" size={15} />
      </button>
    </div>
    <div class="list">
      {#each app.projects as p (p.path)}
        {@const runs = app.runsIn(p.path)}
        <button
          class="plain"
          class:on={app.page === "project" && app.project === p.path}
          onclick={() => app.go("project", p.path)}
        >
          <span class="ellipsis grow">{p.name}</span>
          {#if runs.length}<i
              class="dot"
              class:pulse={runs.some((r) => app.status(r) === "working")}
              title="{runs.length} running"
            ></i>{/if}
        </button>
      {/each}
    </div>
    <button
      class="primary start"
      onclick={() => (app.starting = { project: app.page === "project" ? app.project : "" })}
    >
      <Icon name="agent" />Start agent
    </button>
  </nav>
  <div class="main">
    <main>
      {#if app.page === "overview"}<Overview />
      {:else if app.page === "agents"}<Agents />
      {:else if app.page === "disk"}<Disk />
      {:else if app.page === "settings"}<Settings />
      {:else if app.page === "new"}<NewProject />
      {:else if app.page === "import"}<Import />
      {:else if app.current}{#key app.project}<Project project={app.current} />{/key}{/if}
    </main>
    <Dock />
  </div>
</div>

{#if app.starting}
  <StartAgent request={app.starting} onclose={() => (app.starting = null)} />
{/if}

{#if app.question}
  {@const q = app.question}
  <Modal title={q.title} width={480} onclose={() => finish(null)}>
    {#if q.body}<p class="body">{q.body}</p>{/if}
    {#if q.code}<pre class="notice">{q.code}</pre>{/if}
    {#if q.input !== undefined}
      <input
        use:focus
        aria-label={q.title}
        bind:value={answer}
        onkeydown={(e) => e.key === "Enter" && answer.trim() && finish(answer.trim())}
      />
    {/if}
    {#snippet footer()}
      <button onclick={() => finish(null)}>Cancel</button>
      <button
        class={q.danger ? "danger" : "primary"}
        disabled={q.input !== undefined && !answer.trim()}
        onclick={() => finish(answer.trim())}
      >
        {q.action}
      </button>
    {/snippet}
  </Modal>
{/if}

{#if app.closing}
  <Modal title="Stop everything and quit?" width={480} onclose={() => (app.closing = false)}>
    <p>{plural(app.terms.filter((t) => t.running).length, "terminal is", "terminals are")} still running:</p>
    <ul>
      {#each app.terms.filter((t) => t.running) as t (t.run.id)}<li>
          {t.run.title} <span class="muted">in {app.name(t.run.project)}</span>
        </li>{/each}
    </ul>
    <p class="muted">Agent sessions are saved. You can resume or repeat them next time.</p>
    {#snippet footer()}
      <button disabled={stopping} onclick={() => (app.closing = false)}>Keep working</button>
      <button
        class="danger"
        disabled={stopping}
        onclick={() => {
          stopping = true;
          void call("quit");
        }}
      >
        {stopping ? "Stopping…" : "Stop and quit"}
      </button>
    {/snippet}
  </Modal>
{/if}

<div class="toasts" aria-live="polite">
  {#each app.toasts as t (t.id)}
    <div class="toast" class:err={t.bad}>
      <span class="grow">{t.text}</span>
      <button
        class="plain small icon"
        aria-label="Dismiss"
        onclick={() => (app.toasts = app.toasts.filter((x) => x.id !== t.id))}
      >
        <Icon name="x" size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .shell {
    display: flex;
    height: 100%;
  }
  nav {
    width: 218px;
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 12px 10px;
    border-right: 1px solid var(--line);
    background: var(--page);
  }
  nav button.plain:not(.icon) {
    justify-content: flex-start;
    width: 100%;
    padding: 0 9px;
    text-align: left;
    font-weight: 500;
  }
  nav button.on {
    background: color-mix(in srgb, var(--ink) 9%, transparent) !important;
  }
  .brand {
    font-weight: 700;
    font-size: 16px;
    letter-spacing: -0.02em;
    padding: 2px 9px 12px;
  }
  .count {
    font-size: 12px;
    font-weight: 600;
    padding: 0 7px;
    border-radius: 99px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .head {
    padding: 16px 0 4px 9px;
    gap: 0;
    font-size: 13px;
    color: var(--ink-2);
    font-weight: 550;
  }
  .list {
    flex: 1;
    overflow: auto;
    display: grid;
    align-content: start;
    gap: 1px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--good-fill);
    flex: none;
  }
  .start {
    margin-top: 8px;
  }
  .main {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  main {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  main > :global(.page) {
    max-width: 1180px;
    margin: 0 auto;
    padding: 24px 28px 48px;
  }
  .body {
    margin-bottom: 12px;
    white-space: pre-line;
  }
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: grid;
    gap: 8px;
    width: min(420px, 90vw);
    z-index: 50;
  }
  .toast {
    display: flex;
    gap: 8px;
    align-items: start;
    padding: 10px 8px 10px 14px;
    border-radius: 10px;
    background: var(--raised);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow);
    overflow-wrap: anywhere;
  }
  .toast.err {
    background: var(--bad-soft);
    border-color: var(--bad);
  }
</style>
