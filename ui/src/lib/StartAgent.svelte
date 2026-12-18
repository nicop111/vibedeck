<script lang="ts">
  import Attach, { attachBlob, pasted } from "./Attach.svelte";
  import { call, isImage, type Preset } from "./api";
  import Icon from "./Icon.svelte";
  import Img from "./Img.svelte";
  import Modal from "./Modal.svelte";
  import { app, type StartRequest } from "./state.svelte";

  let { request, onclose }: { request: StartRequest; onclose: () => void } = $props();
  const installed = $derived(app.agents.filter((a) => a.path));
  // svelte-ignore state_referenced_locally
  const r = request;
  let project = $state(r.project ?? app.project ?? "");
  let agent = $state(r.agent ?? "");
  let args = $state(r.args ?? "");
  let prompt = $state(r.prompt ?? "");
  let title = $state(r.title ?? "");
  let files = $state<string[]>(r.files ?? []);
  let presets = $state<Preset[]>([]);
  let preset = $state(0);
  let busy = $state(false);

  $effect(() => {
    void call<Preset[]>("presets").then((p) => (presets = p));
  });
  $effect(() => {
    if (!agent && installed.length) {
      void call<string | null>("setting_get", { key: "agent" }).then((a) => {
        if (!agent) agent = installed.some((i) => i.id === a) ? a! : installed[0]!.id;
      });
    }
  });

  function usePreset() {
    const p = presets.find((p) => p.id === preset);
    if (p) ({ agent, args, prompt } = p);
  }
  async function savePreset() {
    const name = await app.ask("Name of the preset", title);
    if (name && (await app.try(call("preset_save", { preset: { id: 0, name, agent, args, prompt } }))) !== undefined) {
      presets = await call("presets");
      app.toast("Preset saved. It is available in every project.");
    }
  }
  async function paste(e: ClipboardEvent) {
    const found = pasted(e);
    if (!found.length || !project) return;
    e.preventDefault();
    for (const f of found) {
      const p = await app.try(attachBlob(project, f.name || "pasted.png", f));
      if (p) files.push(p);
    }
  }
  async function start() {
    busy = true;
    const full = files.length
      ? `${prompt.trim()}\n\nI attached these files, open them first:\n${files.map((f) => `- ${f}`).join("\n")}`.trim()
      : prompt;
    // Ids of another project mean something else.
    const items = project === r.project ? (r.items ?? []) : [];
    const run = await app.launch("run_agent", { project, agent, args, prompt: full, title, items });
    busy = false;
    if (run) {
      void call("setting_set", { key: "agent", value: agent });
      onclose();
    }
  }
</script>

<Modal title="Start an agent" width={680} {onclose}>
  <div class="stack" onpaste={paste}>
    {#if !installed.length}
      <p class="notice">No agent command line tool was found. Install one, or add its command in Settings.</p>
    {/if}
    <div class="form2">
      <label class="field">
        <span>Project</span>
        <select bind:value={project} onchange={() => (files = [])}>
          <option value="" disabled>Choose a project</option>
          {#each app.projects as p (p.path)}<option value={p.path}>{p.name}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>Agent</span>
        <select bind:value={agent}>
          {#each installed as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
        </select>
      </label>
      {#if presets.length}
        <label class="field">
          <span>Preset</span>
          <select bind:value={preset} onchange={usePreset}>
            <option value={0}>None</option>
            {#each presets as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
          </select>
        </label>
      {/if}
    </div>
    <label class="field">
      <span>First prompt</span>
      <textarea rows="6" bind:value={prompt} placeholder="What should the agent do? Leave empty to just open it."
      ></textarea>
    </label>
    <div class="row wrap">
      <Attach {project} onfiles={(f) => files.push(...f)} />
      <span class="muted small-text">You can also paste an image or drop files here.</span>
    </div>
    {#if files.length}
      <ul>
        {#each files as f (f)}
          <li>
            {#if isImage(f)}<div class="thumb"><Img {project} path={f} alt={f} /></div>{:else}<Icon name="note" />{/if}
            <span class="grow ellipsis small-text">{f.split("/").pop()}</span>
            <button
              class="plain small icon"
              aria-label="Remove {f}"
              onclick={() => (files = files.filter((x) => x !== f))}
            >
              <Icon name="x" size={14} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <details>
      <summary>Options</summary>
      <div class="form2">
        <label class="field">
          <span>Session title</span><input bind:value={title} placeholder="Taken from the prompt" />
        </label>
        <label class="field">
          <span>Extra arguments</span><input class="mono" bind:value={args} placeholder="--model …" />
        </label>
      </div>
    </details>
  </div>
  {#snippet footer()}
    <button class="plain" onclick={savePreset} disabled={!agent}><Icon name="star" />Save as preset</button>
    <span class="grow"></span>
    <button onclick={onclose}>Cancel</button>
    <button class="primary" disabled={!project || !agent || busy} onclick={start}>
      <Icon name="play" size={14} />Start
    </button>
  {/snippet}
</Modal>

<style>
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
    gap: 8px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px;
    border: 1px solid var(--line);
    border-radius: 8px;
    min-width: 0;
  }
  .thumb {
    width: 44px;
    height: 40px;
    flex: none;
  }
  summary {
    cursor: pointer;
    font-weight: 550;
    font-size: 13px;
  }
  details .form2 {
    margin-top: 10px;
  }
</style>
