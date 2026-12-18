<script lang="ts">
  import Attach from "../lib/Attach.svelte";
  import { call, isImage, type Attachment, type Note } from "../lib/api";
  import { ago, bytes } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Img from "../lib/Img.svelte";
  import { render } from "../lib/markdown";
  import { app } from "../lib/state.svelte";
  let { project }: { project: string } = $props();
  let notes = $state<Note[]>([]);
  let files = $state<Attachment[]>([]);
  let name = $state("");
  let text = $state("");
  let saved = $state("");
  let preview = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function load() {
    notes = (await app.try(call<Note[]>("note_list", { project }))) ?? [];
    files = (await app.try(call<Attachment[]>("attachments", { project }))) ?? [];
  }
  async function save() {
    clearTimeout(timer);
    if (!name || text === saved) return;
    const [n, t] = [name, text];
    if ((await app.try(call("note_save", { project, name: n, text: t }))) !== undefined) {
      if (n === name) saved = t;
      await load();
    }
  }
  async function open(n: string) {
    await save();
    const t = await app.try(call<string>("note_read", { project, name: n }));
    if (t !== undefined) [name, text, saved] = [n, t, t];
  }
  async function create() {
    const n = await app.ask("Name of the note", new Date().toISOString().slice(0, 10), "Create");
    if (!n) return;
    await save();
    if ((await app.try(call("note_create", { project, name: n }))) === undefined) return;
    await load();
    await open(n);
    preview = false;
  }
  async function rename() {
    const to = await app.ask("Rename note", name);
    if (!to || to === name) return;
    await save();
    if ((await app.try(call("note_rename", { project, name, to }))) === undefined) return;
    name = to;
    await load();
  }
  async function remove() {
    if (
      !(await app.confirm({
        title: `Delete the note "${name}"?`,
        body: "Notes are not in git, so this cannot be undone.",
        action: "Delete",
        danger: true,
      }))
    )
      return;
    clearTimeout(timer);
    await app.try(call("note_delete", { project, name }));
    name = text = saved = "";
    await load();
    if (notes[0]) await open(notes[0].name);
  }
  async function drop(a: Attachment) {
    if (!(await app.confirm({ title: "Delete this attachment?", body: a.path, action: "Delete", danger: true })))
      return;
    await app.try(call("attachment_delete", { project, path: a.path }));
    await load();
  }
  $effect(() => {
    void load().then(() => {
      if (notes[0] && !name) void open(notes[0].name);
    });
    // Leaving the page must not lose the last words.
    return () => void save();
  });
</script>

<p class="muted">Private Markdown files in <code>.notes/</code>. Git ignores them.</p>
<div class="notes panel">
  <aside>
    <button class="plain" onclick={create}><Icon name="plus" />New note</button>
    {#each notes as n (n.name)}
      <button class="plain note" class:on={n.name === name} onclick={() => open(n.name)}>
        <strong class="ellipsis">{n.name}</strong><span class="muted small-text ellipsis">
          {n.preview || ago(n.modified)}
        </span>
      </button>
    {/each}
  </aside>
  {#if name}
    <div class="editor">
      <div class="row bar">
        <h3 class="grow ellipsis">{name}</h3>
        <span class="muted small-text" aria-live="polite">{text === saved ? "Saved" : "Saving…"}</span>
        <button class="plain small" aria-pressed={preview} onclick={() => (preview = !preview)}>
          {preview ? "Edit" : "Preview"}
        </button>
        <button
          class="plain small"
          onclick={() => (app.starting = { project, prompt: `Read my note .notes/${name}.md.\n\n` })}
        >
          <Icon name="agent" size={14} />Give to agent
        </button>
        <button class="plain small icon" aria-label="Rename" onclick={rename}>
          <Icon name="edit" size={14} />
        </button><button class="plain small icon" aria-label="Delete" onclick={remove}>
          <Icon name="trash" size={14} />
        </button>
      </div>
      {#if preview}<div class="md">{@html render(text)}</div>
      {:else}<textarea
          aria-label="Note text"
          spellcheck="true"
          bind:value={text}
          oninput={() => {
            clearTimeout(timer);
            timer = setTimeout(save, 600);
          }}
          onblur={save}></textarea>{/if}
    </div>
  {:else}<div class="empty grow">
      <p>Ideas, to-dos and links that are only for you.</p>
      <button class="primary" onclick={create}>New note</button>
    </div>{/if}
</div>

<section class="stack tight">
  <div class="row">
    <h2 class="grow">Attachments for agents</h2>
    <Attach {project} active={!app.starting} onfiles={load} />
  </div>
  {#if files.length}
    <div class="files">
      {#each files as f (f.path)}
        <div class="panel">
          <div class="thumb">
            {#if isImage(f.path)}<Img {project} path={f.path} alt={f.path} />{:else}<Icon name="note" size={28} />{/if}
          </div>
          <div class="row small-text">
            <span class="grow ellipsis">{f.path.split("/").pop()}</span><span class="muted">{bytes(f.size)}</span>
          </div>
          <div class="row">
            <button class="small grow" onclick={() => (app.starting = { project, files: [f.path] })}>
              Give to agent
            </button><button class="plain small icon" aria-label="Delete {f.path}" onclick={() => drop(f)}>
              <Icon name="trash" size={14} />
            </button>
          </div>
        </div>{/each}
    </div>
  {:else}<p class="muted">Images, sketches and documents you hand to agents are kept here, also ignored by git.</p>{/if}
</section>

<style>
  .notes {
    display: flex;
    min-height: 420px;
    overflow: hidden;
  }
  aside {
    width: 220px;
    flex: none;
    border-right: 1px solid var(--line);
    padding: 8px;
    display: grid;
    gap: 2px;
    align-content: start;
    overflow: auto;
    max-height: 60vh;
  }
  aside button {
    justify-content: flex-start;
  }
  .note {
    display: grid;
    justify-items: start;
    gap: 0;
    padding: 6px 10px;
    text-align: left;
    font-weight: 450;
    min-width: 0;
  }
  .note > * {
    max-width: 100%;
  }
  .note.on {
    background: var(--sunken);
  }
  .editor {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    padding: 8px 10px 8px 16px;
    border-bottom: 1px solid var(--line);
    gap: 4px;
  }
  .editor textarea {
    flex: 1;
    border: 0;
    border-radius: 0;
    resize: none;
    padding: 14px 16px;
    font-family: var(--mono);
    font-size: 13px;
    line-height: 1.65;
    outline-offset: -2px;
  }
  .md {
    padding: 14px 18px;
    overflow: auto;
    max-height: 60vh;
  }
  .md :global(p),
  .md :global(ul) {
    margin: 0 0 10px;
  }
  .md :global(pre) {
    background: var(--sunken);
    padding: 8px 12px;
    border-radius: 6px;
    margin-bottom: 10px;
  }
  .files {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 12px;
  }
  .files .panel {
    padding: 8px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    min-width: 0;
  }
  .thumb {
    height: 110px;
    background: var(--sunken);
    border-radius: 6px;
    display: grid;
    place-items: center;
    overflow: hidden;
  }
</style>
