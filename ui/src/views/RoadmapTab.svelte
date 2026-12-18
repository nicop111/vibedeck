<script lang="ts">
  import { call, type Edit, type Entry, type Item, type ItemState, type Roadmap } from "../lib/api";
  import { ago, dateTime, day, plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip";

  let { project }: { project: string } = $props();
  let map = $state<Roadmap | null>(null);
  let entries = $state<Entry[]>([]);
  let open = $state<string | null>(null);
  let adding = $state<number | null>(null);
  let title = $state("");
  let milestone = $state<{ title: string; target: string } | null>(null);
  let editing = $state<{ id: string; title: string; notes: string } | null>(null);
  let all = $state(false);
  let selected = $state<string[]>([]);

  $effect(() => {
    void app.version;
    // Agents change the roadmap while they work.
    if (app.runsIn(project).length) void app.activity;
    void app.try(call<Roadmap>("roadmap_view", { project })).then((m) => m && (map = m));
    void call<Entry[]>("progress_list", { project })
      .then((e) => (entries = e))
      .catch(() => {});
  });
  async function edit(e: Edit) {
    const m = await app.try(call<Roadmap>("roadmap_edit", { project, edit: e }));
    if (m) map = m;
    return !!m;
  }
  async function save() {
    const { id, title, notes } = editing!;
    if (title.trim() && (await edit({ op: "set", id, title, notes }))) editing = null;
  }
  /** Items nested below an item. They are deleted with it. */
  function nested(i: Item) {
    const all = map?.milestones.find((m) => m.items.includes(i))?.items ?? [];
    const below = all.slice(all.indexOf(i) + 1);
    const end = below.findIndex((x) => x.depth <= i.depth);
    return end < 0 ? below : below.slice(0, end);
  }
  async function remove(i: Item) {
    const agent = worker(i);
    const below = nested(i);
    const body = [
      i.title,
      below.length && `${plural(below.length, "item")} below it will be deleted too.`,
      agent && `The agent "${agent.title}" has this item and keeps running.`,
      "Its commits stay. The id is not used again.",
    ];
    const yes = await app.confirm({
      title: `Delete ${i.id}?`,
      body: body.filter(Boolean).join("\n\n"),
      action: "Delete",
      danger: true,
    });
    if (yes) await edit({ op: "delete", id: i.id! });
  }
  const next: Record<ItemState, ItemState> = { open: "doing", doing: "done", done: "open" };
  const label: Record<ItemState, string> = { open: "Open", doing: "In progress", done: "Done" };
  const items = $derived(map?.milestones.flatMap((m) => m.items) ?? []);
  const withIds = $derived(items.filter((i) => i.id));
  const done = (l: Item[]) => l.filter((i) => i.state === "done").length;
  /** The running agent that has this item. */
  const worker = (i: Item) =>
    i.id && i.state !== "done" ? app.runsIn(project).find((r) => r.items.includes(i.id!)) : undefined;
  const selectable = (i: Item) => !!i.id && i.state !== "done" && !worker(i);
  const chosen = $derived(items.filter((i) => selectable(i) && selected.includes(i.id!)));
  // Started or finished items must not come back as selected later.
  $effect(() => {
    if (map && chosen.length !== selected.length) selected = chosen.map((i) => i.id!);
  });
  const today = new Date().toISOString().slice(0, 10);

  /** Commits per week, the last 26 weeks. */
  const weeks = $derived.by(() => {
    const w = Array<number>(26).fill(0);
    const now = Date.now() / 1000;
    for (const t of map?.activity ?? []) {
      const i = 25 - Math.floor((now - t) / 604800);
      if (i >= 0 && i < 26) w[i]!++;
    }
    return w.map((n, i) => ({
      n,
      from: new Date((now - (26 - i) * 604800) * 1000).toLocaleDateString(undefined, {
        day: "numeric",
        month: "short",
      }),
    }));
  });
  const peak = $derived(Math.max(1, ...weeks.map((w) => w.n)));
</script>

{#if map && !map.exists}
  <div class="panel empty">
    <h2>No ROADMAP.md yet</h2>
    <p>The setup creates one. An agent can then fill it from your existing plans and commits.</p>
    <button class="primary" onclick={() => (app.tab = "setup")}>Go to setup</button>
  </div>
{:else if map}
  <div class="rail" style:--n={map.milestones.length}>
    {#each map.milestones as m, i (m.line)}
      {@const n = done(m.items)}
      {@const full = m.items.length > 0 && n === m.items.length}
      <a
        class="stop"
        href="#m{i}"
        class:full
        onclick={(e) => {
          e.preventDefault();
          document.getElementById(`m${i}`)?.scrollIntoView({ behavior: "smooth" });
        }}
      >
        <span class="node">
          {#if full}<Icon name="check" size={14} />{:else}<i
              class:some={n > 0 || m.items.some((x) => x.state === "doing")}
            ></i>{/if}
        </span>
        <strong>{m.title}</strong>
        <span class="bar"><i style:width="{m.items.length ? (n / m.items.length) * 100 : 0}%"></i></span>
        <span class="small-text muted">
          {n} of {m.items.length} done{#if m.target}<br /><span class:bad={!full && m.target < today}>
              {!full && m.target < today ? "Was due" : "Target"}
              {day(m.target)}
            </span>{/if}
        </span>
      </a>
    {/each}
  </div>

  <div class="panel pad">
    <div class="row">
      <h3 class="grow">Commits per week</h3>
      <span class="muted small-text">{plural(map.activity.length, "commit")} in 26 weeks</span>
    </div>
    <div class="weeks" role="img" aria-label="Commits per week: {weeks.map((w) => w.n).join(', ')}">
      {#each weeks as w, i (i)}<div use:tip={`Week from ${w.from}: ${plural(w.n, "commit")}`}>
          <i style:height="{w.n ? Math.max(6, (w.n / peak) * 100) : 0}%"></i>
        </div>{/each}
    </div>
    <div class="row small-text muted"><span class="grow">{weeks[0]!.from}</span><span>Now</span></div>
  </div>

  {#if items.length > withIds.length}
    <div class="notice row">
      <span class="grow">
        {plural(items.length - withIds.length, "item has", "items have")} no id, so commits cannot be linked.
      </span><button class="small" onclick={() => edit({ op: "assign_ids" })}>Assign ids</button>
    </div>
  {/if}
  {#if map.missing.length}
    <div class="notice">
      <span class="warn">These linked commits are not on this branch:</span>
      <span class="mono">{map.missing.join(", ")}</span>. They were probably rewritten. Open the item to remove them.
    </div>
  {/if}

  {#each map.milestones as m, mi (m.line)}
    <section class="panel" id="m{mi}">
      <div class="row head">
        <h2 class="grow">{m.title}</h2>
        {#if m.items.some((i) => selectable(i) && !selected.includes(i.id!))}<button
            class="plain small"
            onclick={() => (selected = [...new Set([...selected, ...m.items.filter(selectable).map((i) => i.id!)])])}
          >
            Select unfinished
          </button>{/if}
        <button
          class="plain small"
          onclick={() => {
            adding = mi;
            title = "";
          }}
        >
          <Icon name="plus" size={14} />Item
        </button>
      </div>
      {#each m.items as i (i.line)}
        {@const agent = worker(i)}
        <div class="item" style:padding-left="{12 + i.depth * 22}px">
          <div class="row">
            <input
              type="checkbox"
              class="select"
              class:none={i.state === "done" || !i.id}
              aria-label="Select {i.id}"
              disabled={!selectable(i)}
              value={i.id}
              bind:group={selected}
            />
            <button
              class="state {i.state}"
              disabled={!i.id}
              aria-label="{label[i.state]}. Set to {label[next[i.state]]}"
              use:tip={label[i.state]}
              onclick={() => edit({ op: "set", id: i.id!, state: next[i.state] })}
            >
              {#if i.state === "done"}<Icon name="check" size={13} />{:else if i.state === "doing"}<i></i>{/if}
            </button>
            <button
              class="plain grow body"
              aria-expanded={open === i.id}
              disabled={!i.id}
              onclick={() => (open = open === i.id ? null : i.id)}
            >
              <span class="muted mono">{i.id ?? ""}</span><span class="grow txt" class:finished={i.state === "done"}>
                {i.title}
              </span>
              {#if i.commits.length}<span class="chip">{plural(i.commits.length, "commit")}</span>{/if}
            </button>
            {#if agent}
              {@const status = app.status(agent)}
              <button
                class="small agent"
                class:queued={i.state === "open"}
                use:tip={`${agent.title}. Click to show the agent.`}
                onclick={() => app.show(agent, true)}
              >
                <Icon name="agent" size={14} />{i.state === "open" ? "Queued" : `Agent: ${status}`}
              </button>
            {/if}
            {#if i.id}
              <button
                class="plain small icon tool"
                aria-label="Edit {i.id}"
                use:tip={"Edit"}
                onclick={() => (editing = { id: i.id!, title: i.title, notes: i.notes })}
              >
                <Icon name="edit" size={14} />
              </button>
              <button
                class="plain small icon tool"
                aria-label="Delete {i.id}"
                use:tip={"Delete"}
                onclick={() => remove(i)}
              >
                <Icon name="trash" size={14} />
              </button>
            {/if}
          </div>
          {#if i.id && open === i.id}
            {@const log = entries.filter((e) => e.items.includes(i.id!))}
            <div class="detail stack tight">
              {#if i.notes}<p class="notes">{i.notes}</p>{/if}
              {#each i.commits as h (h)}
                {@const c = map.commits[h]}
                <div class="row commit">
                  <code>{h.slice(0, 7)}</code>
                  {#if c}<span class="grow ellipsis">{c.subject}</span><span
                      class="muted small-text"
                      use:tip={dateTime(c.time)}
                    >
                      {ago(c.time)}
                    </span>{:else}<span class="grow warn">Not on this branch</span>{/if}
                  <button
                    class="plain small icon"
                    aria-label="Unlink {h}"
                    use:tip={"Unlink"}
                    onclick={() => edit({ op: "unlink", id: i.id!, commit: h })}
                  >
                    <Icon name="x" size={13} />
                  </button>
                </div>
              {:else}<p class="muted small-text">No commits linked yet.</p>{/each}
              {#if log.length}<p class="small-text">
                  Progress: {#each log as e, n (e.dir)}{n ? ", " : ""}<button
                      class="link"
                      onclick={() => (app.tab = "progress")}
                    >
                      {e.title}
                    </button>{/each}
                </p>{/if}
              {#if selectable(i)}<div class="row">
                  <button class="small" onclick={() => app.implement(project, [i])}>
                    <Icon name="agent" size={14} />Implement
                  </button>
                </div>{/if}
            </div>
          {/if}
        </div>
      {:else}<p class="muted none">No items yet.</p>{/each}
      {#if adding === mi}
        <form
          class="row add"
          onsubmit={async (e) => {
            e.preventDefault();
            if (title.trim() && (await edit({ op: "add_item", milestone: mi, title }))) title = "";
          }}
        >
          <!-- svelte-ignore a11y_autofocus -->
          <input
            autofocus
            aria-label="New item"
            placeholder="New item"
            bind:value={title}
            onkeydown={(e) => e.key === "Escape" && (adding = null)}
          /><button class="primary">Add</button><button type="button" onclick={() => (adding = null)}>Done</button>
        </form>
      {/if}
    </section>
  {/each}

  {#if chosen.length}
    <div class="panel row chosen">
      <span class="grow">
        <strong>{plural(chosen.length, "item")} selected</strong>
        <span class="muted">{chosen.map((i) => i.id).join(", ")}</span>
      </span>
      <button onclick={() => (selected = [])}>Clear</button>
      <button class="primary" onclick={() => app.implement(project, chosen)}><Icon name="agent" />Implement</button>
    </div>
  {/if}

  {#if milestone}
    <form
      class="panel pad row"
      onsubmit={async (e) => {
        e.preventDefault();
        if (
          milestone?.title.trim() &&
          (await edit({ op: "add_milestone", title: milestone.title, target: milestone.target || null }))
        )
          milestone = null;
      }}
    >
      <input aria-label="Milestone" placeholder="Milestone" bind:value={milestone.title} /><input
        class="date"
        type="date"
        aria-label="Target date"
        bind:value={milestone.target}
      /><button class="primary">Add</button><button type="button" onclick={() => (milestone = null)}>Cancel</button>
    </form>
  {:else}
    <div class="row">
      <button onclick={() => (milestone = { title: "", target: "" })}><Icon name="plus" />Milestone</button><button
        onclick={() => app.migrate(project)}
      >
        <Icon name="agent" />Fill from existing plans
      </button>
    </div>
  {/if}

  {#if map.unlinked.length && withIds.length}
    <section class="stack tight">
      <div class="row">
        <h2 class="grow">Commits without a roadmap item</h2>
        <button
          use:tip={"An agent links the commits that clearly belong to an item, and leaves out the others"}
          onclick={() => app.linkCommits(project)}
        >
          <Icon name="agent" />Link with an agent
        </button>
      </div>
      <div class="panel list">
        {#each all ? map.unlinked : map.unlinked.slice(0, 8) as c (c.hash)}
          <div class="row">
            <code>{c.short}</code><span class="grow ellipsis">{c.subject}</span><span class="muted small-text">
              {ago(c.time)}
            </span>
            <select
              class="pick"
              aria-label="Link {c.short} to an item"
              value=""
              onchange={(e) => {
                const id = e.currentTarget.value;
                e.currentTarget.value = "";
                if (id) void edit({ op: "link", id, commit: c.hash });
              }}
            >
              <option value="">Link to…</option>{#each withIds as i (i.id)}<option value={i.id}>
                  {i.id}: {i.title}
                </option>{/each}
            </select>
          </div>
        {/each}
      </div>
      {#if map.unlinked.length > 8}<button class="link" onclick={() => (all = !all)}>
          {all ? "Show fewer" : `Show ${map.unlinked.length} commits`}
        </button>{/if}
    </section>
  {/if}
{/if}

{#if editing}
  <Modal title="Edit {editing.id}" onclose={() => (editing = null)}>
    <form
      id="edit-item"
      class="stack"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <label class="field"><span>Title</span><input bind:value={editing.title} /></label>
      <label class="field">
        <span>Description</span>
        <textarea rows="6" bind:value={editing.notes} placeholder="Details for you and the agents. Optional."
        ></textarea>
      </label>
    </form>
    {#snippet footer()}
      <button onclick={() => (editing = null)}>Cancel</button>
      <button class="primary" form="edit-item" disabled={!editing!.title.trim()}>Save</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .tool {
    flex: none;
    color: var(--ink-2);
  }
  .select {
    flex: none;
    margin: 0 4px 0 0;
  }
  .select.none {
    visibility: hidden;
    padding: 0;
  }
  .agent {
    flex: none;
    color: var(--accent);
  }
  .agent.queued {
    color: var(--ink-2);
  }
  .chosen {
    position: sticky;
    bottom: 12px;
    z-index: 2;
    padding: 10px 12px 10px 16px;
    border-color: var(--accent);
  }
  .rail {
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(150px, 1fr));
    overflow-x: auto;
    padding-top: 4px;
  }
  .stop {
    position: relative;
    display: grid;
    gap: 5px;
    align-content: start;
    padding-right: 18px;
    color: inherit;
    text-decoration: none;
  }
  .stop::before {
    content: "";
    position: absolute;
    top: 11px;
    left: 24px;
    right: 0;
    height: 2px;
    background: var(--line-strong);
  }
  .stop.full::before {
    background: var(--accent);
  }
  .stop:last-child::before {
    display: none;
  }
  .node {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    background: var(--page);
    display: grid;
    place-items: center;
    z-index: 1;
  }
  .node i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .node i.some {
    background: var(--accent);
  }
  .full .node {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .bar {
    height: 5px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
    max-width: 160px;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .weeks {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 72px;
    margin: 10px 0 4px;
    border-bottom: 1px solid var(--line-strong);
  }
  .weeks div {
    flex: 1;
    height: 100%;
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }
  .weeks i {
    width: 100%;
    max-width: 24px;
    background: var(--c-source);
    border-radius: 4px 4px 0 0;
  }
  .weeks div:hover i {
    filter: brightness(1.15);
  }
  .head {
    padding: 10px 10px 10px 16px;
    border-bottom: 1px solid var(--line);
  }
  section {
    scroll-margin-top: 12px;
  }
  .item {
    padding: 2px 10px 2px 12px;
    border-bottom: 1px solid var(--line);
  }
  .item:last-child {
    border: 0;
  }
  .item .row {
    min-width: 0;
  }
  .state {
    width: 20px;
    min-height: 20px;
    height: 20px;
    padding: 0;
    border-radius: 50%;
    border-width: 2px;
    flex: none;
  }
  .state.doing {
    border-color: var(--accent);
  }
  .state.doing i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
  }
  .state.done {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .body {
    justify-content: flex-start;
    text-align: left;
    white-space: normal;
    padding: 6px 8px;
    font-weight: 450;
  }
  .body:disabled {
    opacity: 1;
  }
  .finished {
    color: var(--ink-2);
  }
  .detail {
    padding: 4px 8px 12px 36px;
  }
  .commit {
    min-height: 26px;
  }
  .notes {
    white-space: pre-wrap;
  }
  .none {
    padding: 12px 16px;
  }
  .add {
    padding: 10px 12px;
  }
  .date {
    max-width: 170px;
  }
  .list .row {
    padding: 5px 8px 5px 14px;
    border-bottom: 1px solid var(--line);
  }
  .list .row:last-child {
    border: 0;
  }
  .pick {
    max-width: 150px;
    min-height: 28px !important;
    padding: 2px 8px !important;
    font-size: 13px;
  }
</style>
