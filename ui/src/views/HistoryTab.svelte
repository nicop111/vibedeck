<script lang="ts">
  import { tick } from "svelte";
  import { IMAGES, call, pickFiles, type Entry, type Roadmap } from "../lib/api";
  import { day, plural, timeOfDay } from "../lib/format";
  import GitHistory from "../lib/GitHistory.svelte";
  import Icon from "../lib/Icon.svelte";
  import Img from "../lib/Img.svelte";
  import { render } from "../lib/markdown";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip";
  let { project }: { project: string } = $props();
  let entries = $state<Entry[] | null>(null);
  let map = $state<Roadmap | null>(null);
  let view = $state<number | null>(null);
  let marked = $state<string[]>([]);
  let comparing = $state(false);
  let split = $state(50);
  let draft = $state<{ title: string; text: string; items: string[]; commits: string[]; images: string[] } | null>(
    null,
  );
  let shown = $state(20);
  let commits = $state(false);

  $effect(() => {
    void app.version;
    void app.try(call<Entry[]>("progress_list", { project })).then((e) => e && (entries = e));
    void call<Roadmap>("roadmap_view", { project })
      .then((r) => (map = r))
      .catch(() => {});
  });
  // Newest first, because those are the ones to document.
  const items = $derived((map?.milestones.flatMap((m) => m.items) ?? []).filter((i) => i.id).reverse());
  const commit = (h: string) =>
    map?.commits[h] ??
    [...Object.values(map?.commits ?? {}), ...(map?.unlinked ?? [])].find((c) => c.hash.startsWith(h));
  /** Commits of the chosen items, which the new entry gets anyway. */
  const linked = $derived.by(() => {
    const hashes = items.filter((i) => draft?.items.includes(i.id!)).flatMap((i) => i.commits);
    return [...new Set(hashes.flatMap((h) => commit(h) ?? []))];
  });
  const images = $derived((entries ?? []).flatMap((e) => e.images.map((path) => ({ path, e }))));
  const pair = $derived(
    marked.toSorted((a, b) => images.findIndex((i) => i.path === b) - images.findIndex((i) => i.path === a)),
  );
  const mark = (p: string) => (marked = marked.includes(p) ? marked.filter((m) => m !== p) : [...marked, p].slice(-2));
  async function save() {
    const r = await app.try(
      call<string>("progress_add", {
        project,
        title: draft!.title,
        text: draft!.text,
        items: draft!.items,
        commits: draft!.commits,
        images: draft!.images,
      }),
    );
    if (r) {
      draft = null;
      app.version++;
    }
  }
  /** Switch to the entries and scroll to this one. */
  async function show(e: Entry) {
    commits = false;
    shown = Math.max(shown, (entries ?? []).indexOf(e) + 1);
    await tick();
    document.getElementById(`entry-${e.dir}`)?.scrollIntoView({ block: "center" });
  }
  function key(e: KeyboardEvent) {
    if (view === null) return;
    if (e.key === "ArrowRight") view = Math.min(images.length - 1, view + 1);
    if (e.key === "ArrowLeft") view = Math.max(0, view - 1);
  }
</script>

<svelte:window onkeydown={key} />

<div class="row">
  <div class="switch" role="group" aria-label="View">
    <button class="plain small" aria-pressed={!commits} onclick={() => (commits = false)}>Entries</button>
    <button class="plain small" aria-pressed={commits} onclick={() => (commits = true)}>Git history</button>
  </div>
  <p class="muted grow">
    {commits
      ? ""
      : marked.length === 1
        ? "Mark a second image to compare them."
        : entries
          ? `${plural(entries.length, "entry", "entries")}, ${plural(images.length, "image")}`
          : ""}
  </p>
  {#if !commits}
    {#if marked.length}<button onclick={() => (marked = [])}>Clear marks</button>{/if}
    <button disabled={marked.length !== 2} onclick={() => (comparing = true)}>Compare marked</button>
  {/if}
  <button class="primary" onclick={() => (draft = { title: "", text: "", items: [], commits: [], images: [] })}>
    <Icon name="plus" />Add entry
  </button>
</div>

{#if commits}
  <GitHistory {project} {map} entries={entries ?? []} onentry={show} />
{:else}
  {#if entries && !entries.length}
    <div class="panel empty">
      <h2>No entries yet</h2>
      <p>
        Agents add entries with <code>vibedeck progress add</code>. Folders with existing screenshots can be added in
        Setup.
      </p>
    </div>
  {/if}

  <ol>
    {#each (entries ?? []).slice(0, shown) as e (e.dir)}
      <li id="entry-{e.dir}">
        <time class="muted small-text">
          {#if e.date}{day(e.date.slice(0, 10))}<br />{timeOfDay(e.date)}{/if}
        </time>
        <div class="stack tight">
          <div class="row wrap">
            <h3>{e.title}</h3>
            {#each e.items as id (id)}<button
                class="chip plainchip"
                use:tip={items.find((i) => i.id === id)?.title ?? "Not in the roadmap any more"}
                onclick={() => (app.tab = "roadmap")}
              >
                {id}
              </button>{/each}{#each e.commits as h (h)}<code class="muted" use:tip={commit(h)?.subject ?? "Commit"}>
                {h}
              </code>{/each}
          </div>
          <!-- eslint-disable-next-line svelte/no-at-html-tags -->
          {#if e.text}<div class="md">{@html render(e.text)}</div>{/if}
          {#if e.images.length}
            <div class="shots">
              {#each e.images as p (p)}
                <figure class="panel" class:marked={marked.includes(p)}>
                  <button
                    class="pic"
                    aria-label="Show {p}"
                    onclick={() => (view = images.findIndex((i) => i.path === p))}
                  >
                    <Img {project} path={p} alt={p.split("/").pop()} />
                  </button>
                  <figcaption class="row small-text">
                    <span class="grow ellipsis">{p.split("/").pop()}</span><label class="check">
                      <input
                        type="checkbox"
                        aria-label="Mark {p} to compare"
                        checked={marked.includes(p)}
                        onchange={() => mark(p)}
                      />
                    </label>
                  </figcaption>
                </figure>{/each}
            </div>
          {/if}
        </div>
      </li>
    {/each}
  </ol>
  {#if (entries?.length ?? 0) > shown}<button onclick={() => (shown += 20)}>Show more</button>{/if}
{/if}

{#if view !== null && images[view]}
  <Modal
    title={`${images[view]!.e.title}: ${images[view]!.path.split("/").pop()}`}
    width={1500}
    onclose={() => (view = null)}
  >
    <div class="full"><Img {project} path={images[view]!.path} alt={images[view]!.path} /></div>
    {#snippet footer()}
      <button onclick={() => app.try(call("project_open", { project, target: "file", path: images[view!]!.path }))}>
        Open in image viewer
      </button><span class="grow"></span>
      <button disabled={view === 0} onclick={() => view!--}>Newer</button><button
        disabled={view === images.length - 1}
        onclick={() => view!++}
      >
        Older
      </button>
    {/snippet}
  </Modal>
{/if}

{#if comparing && pair.length === 2}
  <Modal title="Before and after" width={1500} onclose={() => (comparing = false)}>
    <div class="full compare">
      <Img {project} path={pair[0]!} alt="Before" />
      <div class="over" style:clip-path="inset(0 0 0 {split}%)"><Img {project} path={pair[1]!} alt="After" /></div>
      <i style:left="{split}%"></i>
    </div>
    <label class="row small-text slide">
      <span class="ellipsis">{pair[0]!.split("/").slice(-2).join("/")}</span><input
        type="range"
        aria-label="Divider"
        min="0"
        max="100"
        bind:value={split}
      /><span class="ellipsis">{pair[1]!.split("/").slice(-2).join("/")}</span>
    </label>
  </Modal>
{/if}

{#if draft}
  <Modal title="Add history entry" onclose={() => (draft = null)}>
    <div class="stack">
      <label class="field"><span>Title</span><input bind:value={draft.title} /></label>
      <label class="field"><span>Text</span><textarea rows="4" bind:value={draft.text}></textarea></label>
      {#if items.length}
        <fieldset>
          <legend>Roadmap items</legend>
          <div class="choices">
            {#each items as i (i.id)}<label class="check">
                <input type="checkbox" value={i.id} bind:group={draft.items} />
                <span class="muted mono">{i.id}</span><span class="ellipsis">{i.title}</span>
              </label>{/each}
          </div>
        </fieldset>
      {/if}
      {#if linked.length || map?.unlinked.length}
        <fieldset>
          <legend>Commits</legend>
          <div class="choices">
            {#each linked as c (c.hash)}<label class="check">
                <input type="checkbox" checked disabled />
                <code class="muted">{c.short}</code><span class="ellipsis">{c.subject}</span>
              </label>{/each}
            {#each map?.unlinked ?? [] as c (c.hash)}<label class="check">
                <input type="checkbox" value={c.hash} bind:group={draft.commits} />
                <code class="muted">{c.short}</code><span class="ellipsis">{c.subject}</span>
              </label>{/each}
          </div>
          <p class="muted small-text">
            Commits of the chosen items are included. Without any commit, the entry gets the last one.
          </p>
        </fieldset>
      {/if}
      <div class="row wrap">
        <button onclick={async () => draft!.images.push(...(await pickFiles("Choose images", IMAGES)))}>
          <Icon name="image" />Add images
        </button>{#each draft.images as i (i)}<span class="chip">{i.split("/").pop()}</span>{/each}
      </div>
    </div>
    {#snippet footer()}<button onclick={() => (draft = null)}>Cancel</button><button
        class="primary"
        disabled={!draft!.title.trim()}
        onclick={save}
      >
        Add
      </button>{/snippet}
  </Modal>
{/if}

<style>
  .switch {
    display: flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--r);
    background: var(--sunken);
    flex: none;
  }
  .switch [aria-pressed="true"] {
    background: var(--raised) !important;
    border-color: var(--line);
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
    display: grid;
    gap: 5px;
  }
  legend {
    padding: 0 0 5px;
    font-weight: 550;
    font-size: 13px;
  }
  .choices {
    display: grid;
    gap: 4px;
    max-height: 150px;
    overflow: auto;
    padding: 8px 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r);
  }
  .choices .check {
    min-width: 0;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 28px;
  }
  li {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    gap: 16px;
  }
  time {
    padding-top: 1px;
  }
  .md :global(p) {
    margin: 0 0 8px;
    max-width: 75ch;
  }
  .md :global(pre) {
    background: var(--sunken);
    padding: 8px 12px;
    border-radius: 6px;
  }
  .shots {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 12px;
  }
  figure {
    margin: 0;
    overflow: hidden;
  }
  figure.marked {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .pic {
    width: 100%;
    height: 160px;
    padding: 6px;
    border: 0;
    border-radius: 0;
    background: var(--sunken);
    display: block;
  }
  figcaption {
    padding: 5px 10px;
  }
  .plainchip {
    min-height: 0;
    border: 0;
    font-weight: 500;
  }
  .full {
    height: min(74vh, 1000px);
    background: var(--sunken);
    border-radius: 8px;
    overflow: hidden;
  }
  .compare {
    position: relative;
  }
  .over {
    position: absolute;
    inset: 0;
    background: var(--sunken);
  }
  .compare > i {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: var(--accent);
  }
  .slide {
    margin-top: 10px;
  }
  .slide input {
    flex: 1;
  }
  @media (max-width: 900px) {
    li {
      grid-template-columns: 1fr;
      gap: 4px;
    }
  }
</style>
