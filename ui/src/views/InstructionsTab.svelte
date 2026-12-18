<script lang="ts">
  import { call, type Instructions } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import { render } from "../lib/markdown";
  import { app } from "../lib/state.svelte";
  let { project }: { project: string } = $props();
  let data = $state<Instructions | null>(null);
  let added = $state("");
  let editing = $state<{ old: string; text: string } | null>(null);
  let base = $state("");
  let text = $state("");
  let preview = $state(true);
  const dirty = $derived(text !== base);

  async function load() {
    const d = await app.try(call<Instructions>("instructions", { project }));
    if (!d) return;
    data = d;
    // Keep unsaved text. Saving then reports that the file changed.
    if (text === base) base = text = d.text;
  }
  $effect(() => {
    void app.version;
    void load();
  });
  async function edit(old: string | null, next: string | null) {
    const ok = (await app.try(call("instruction_edit", { project, old, new: next }))) !== undefined;
    await load();
    return ok;
  }
  async function add() {
    if (added.trim() && (await edit(null, added))) added = "";
  }
  async function change() {
    if (editing && (await edit(editing.old, editing.text))) editing = null;
  }
  async function remove(rule: string) {
    if (
      await app.confirm({
        title: "Remove this instruction?",
        body: rule.split("\n")[0]!,
        action: "Remove",
        danger: true,
      })
    )
      await edit(rule, null);
  }
  async function save() {
    if ((await app.try(call("instructions_save", { project, base, text }))) === undefined) return;
    base = text;
    app.toast("AGENTS.md saved");
    await load();
  }
  async function reload() {
    text = base;
    await load();
  }
  const submit = (f: () => void) => (e: KeyboardEvent) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) f();
  };
</script>

{#if data}
  <p class="muted">
    What agents should always or never do in this repository. Saved in <code>AGENTS.md</code>, so every agent and
    everyone who works on the project gets the same rules. Commit the file to share it.
  </p>
  {#if data.claude_unlinked}
    <div class="notice row">
      <span class="grow">
        Claude Code does not read these instructions yet, because CLAUDE.md does not include them.
      </span>
      <button class="small" onclick={() => (app.tab = "setup")}>Go to setup</button>
    </div>
  {/if}
  {#if data.others.length}
    <div class="notice row">
      <span class="grow">
        There are rules in other files too, which only some agents read: {#each data.others as o, i (o)}{i
            ? ", "
            : ""}<code>{o}</code>{/each}.
      </span>
      <button class="small" onclick={() => app.migrate(project)}>Migrate with an agent</button>
    </div>
  {/if}

  <section class="stack tight">
    <h2>Instructions</h2>
    <div class="panel">
      {#each data.rules as rule (rule)}
        <div class="rule row">
          {#if editing?.old === rule}
            <textarea
              class="grow"
              rows="3"
              aria-label="Instruction"
              bind:value={editing.text}
              onkeydown={submit(() => void change())}></textarea>
            <button onclick={() => (editing = null)}>Cancel</button>
            <button class="primary" disabled={!editing.text.trim()} onclick={change}>Save</button>
          {:else}
            <!-- render() sanitises the text. -->
            <div class="grow md">{@html render(rule)}</div>
            <button class="plain small icon" aria-label="Edit" onclick={() => (editing = { old: rule, text: rule })}>
              <Icon name="edit" size={14} />
            </button>
            <button class="plain small icon" aria-label="Remove" onclick={() => remove(rule)}>
              <Icon name="trash" size={14} />
            </button>
          {/if}
        </div>
      {/each}
      <div class="rule row">
        <textarea
          class="grow"
          rows="2"
          aria-label="New instruction"
          placeholder="For example: Ask before adding a dependency."
          bind:value={added}
          onkeydown={submit(() => void add())}></textarea>
        <button class="primary" disabled={!added.trim()} onclick={add}><Icon name="plus" />Add</button>
      </div>
    </div>
    <p class="muted small-text">Agents that are already running see a change when they read the file again.</p>
  </section>

  <section class="stack tight">
    <div class="row">
      <h2 class="grow">Whole AGENTS.md</h2>
      <button class="small" aria-pressed={!preview} onclick={() => (preview = !preview)}>
        {preview ? "Edit" : "Preview"}
      </button>
      {#if dirty}<button class="small" onclick={reload}>Discard changes</button>{/if}
      <button class="small primary" disabled={!dirty} onclick={save}>Save file</button>
    </div>
    {#if preview}
      <div class="panel pad md file">
        {#if text.trim()}{@html render(text)}{:else}<p class="muted">The file does not exist yet.</p>{/if}
      </div>
    {:else}<textarea class="mono file" aria-label="AGENTS.md" spellcheck="false" bind:value={text}></textarea>{/if}
  </section>
{/if}

<style>
  .rule {
    padding: 8px 10px 8px 14px;
    border-bottom: 1px solid var(--line);
    align-items: flex-start;
  }
  .rule:last-child {
    border: 0;
  }
  .rule .md {
    min-width: 0;
    padding: 3px 0;
    overflow-wrap: anywhere;
  }
  .rule .md :global(p) {
    margin: 0;
  }
  .file {
    max-height: 60vh;
    overflow: auto;
  }
  textarea.file {
    width: 100%;
    min-height: 50vh;
  }
</style>
