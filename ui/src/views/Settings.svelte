<script lang="ts">
  import { call, type Agent } from "../lib/api";
  import { words } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  let edit = $state<{ agent: Agent; prompt: string; session: string; resume: string; fresh: boolean } | null>(null);

  const open = (a: Agent, fresh = false) =>
    (edit = {
      agent: { ...a },
      prompt: a.prompt.join(", "),
      session: a.session.join(", "),
      resume: a.resume.join(", "),
      fresh,
    });
  async function save() {
    const { agent, prompt, session, resume, fresh } = edit!;
    const id = fresh ? `custom-${agent.command.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}` : agent.id;
    const a = {
      ...agent,
      id,
      command: agent.command.trim(),
      prompt: words(prompt),
      session: words(session),
      resume: words(resume),
    };
    if ((await app.try(call("agent_save", { agent: a }))) === undefined) return;
    edit = null;
    await app.loadAgents();
  }
  async function reset(a: Agent) {
    await app.try(call("agent_reset", { id: a.id }));
    await app.loadAgents();
  }
  function theme(t: string) {
    app.setTheme(t);
    void app.try(call("setting_set", { key: "theme", value: t }));
  }
</script>

<div class="page stack">
  <h1>Settings</h1>
  <section class="stack tight">
    <h2>Appearance</h2>
    <div class="row">
      {#each [["auto", "Like the system"], ["light", "Light"], ["dark", "Dark"]] as const as [t, l] (t)}
        <label class="check">
          <input type="radio" name="theme" checked={app.theme === t} onchange={() => theme(t)} />{l}
        </label>{/each}
    </div>
  </section>
  <section class="stack tight">
    <div class="row">
      <div class="grow">
        <h2>Agents</h2>
        <p class="muted small-text">Every known agent that is installed can be used. Add others by their command.</p>
      </div>
      <button onclick={() => app.loadAgents()}><Icon name="repeat" />Search again</button>
      <button
        onclick={() =>
          open({ id: "", name: "", command: "", prompt: [], session: [], resume: [], custom: true, path: null }, true)}
      >
        <Icon name="plus" />Add agent
      </button>
    </div>
    <div class="panel">
      <table>
        <thead><tr><th>Agent</th><th>Command</th><th>State</th><th></th></tr></thead>
        <tbody>
          {#each app.agents as a (a.id)}
            <tr class:off={!a.path}>
              <td>{a.name}</td><td class="mono">{a.command}</td>
              <td class="small-text">
                {#if a.path}<span class="good">Installed</span>{:else}<span class="muted">Not found</span>{/if}
              </td>
              <td>
                <div class="row end">
                  {#if a.custom}<button class="small" onclick={() => reset(a)}>
                      {a.id.startsWith("custom-") ? "Remove" : "Reset"}
                    </button>{/if}<button class="small" onclick={() => open(a)}>Edit</button>
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
  <p class="muted small-text">vibedeck {app.env.version}. Data is stored only on this computer.</p>
</div>

{#if edit}
  <Modal title={edit.fresh ? "Add agent" : `Edit ${edit.agent.name}`} onclose={() => (edit = null)}>
    <div class="stack">
      <div class="form2">
        <label class="field"><span>Name</span><input bind:value={edit.agent.name} /></label>
        <label class="field">
          <span>Command</span><input class="mono" bind:value={edit.agent.command} placeholder="my-agent" />
        </label>
      </div>
      <p class="muted small-text">
        Arguments are separated by commas. <code>{"{prompt}"}</code> and <code>{"{session}"}</code> are replaced. Leave a
        field empty if the agent does not support it.
      </p>
      <label class="field">
        <span>Arguments for a first prompt</span><input
          class="mono"
          bind:value={edit.prompt}
          placeholder={"-i, {prompt}"}
        />
      </label>
      <label class="field">
        <span>Arguments to resume</span><input class="mono" bind:value={edit.resume} placeholder="--continue" />
      </label>
      <label class="field">
        <span>Arguments that set the session id</span><input
          class="mono"
          bind:value={edit.session}
          placeholder={"--session-id, {session}"}
        />
      </label>
    </div>
    {#snippet footer()}<button onclick={() => (edit = null)}>Cancel</button><button class="primary" onclick={save}>
        Save
      </button>{/snippet}
  </Modal>
{/if}

<style>
  .end {
    justify-content: flex-end;
  }
  .off td {
    color: var(--ink-2);
  }
</style>
