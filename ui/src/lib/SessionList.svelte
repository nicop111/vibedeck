<script lang="ts">
  import { call, type Run } from "./api";
  import { ago, duration } from "./format";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { tip } from "./tip";
  let { project = "" }: { project?: string } = $props();
  let runs = $state<Run[]>([]);

  async function load() {
    runs = (await app.try(call<Run[]>("runs", { project, kind: "agent" }))) ?? [];
  }
  $effect(() => {
    void app.version;
    void app.activity.runs.length;
    void project;
    void load();
  });
  const agent = (id: string) => app.agents.find((a) => a.id === id);

  async function rename(r: Run) {
    const title = await app.ask("Rename session", r.title);
    if (title && (await app.try(call("run_rename", { id: r.id, title }))) !== undefined) await load();
  }
  async function preset(r: Run) {
    const name = await app.ask("Name of the preset", r.title);
    if (
      name &&
      (await app.try(
        call("preset_save", { preset: { id: 0, name, agent: r.what, args: r.args, prompt: r.prompt } }),
      )) !== undefined
    )
      app.toast("Preset saved. Choose it when you start an agent.");
  }
  async function remove(r: Run) {
    if (
      !(await app.confirm({
        title: `Remove "${r.title}" from the list?`,
        body: "The agent's own history is not deleted.",
        action: "Remove",
        danger: true,
      }))
    )
      return;
    await app.try(call("run_delete", { id: r.id }));
    app.closeTerm(r.id);
    await load();
  }
</script>

{#if runs.length}
  <div class="panel">
    <table>
      <thead>
        <tr>
          <th>Session</th>{#if !project}<th>Project</th>{/if}<th>Agent</th><th>State</th><th>
            <span class="sr">Actions</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {#each runs as r (r.id)}
          {@const running = app.activity.running[r.id] !== undefined}
          <tr>
            <td class="name"><div class="ellipsis" use:tip={r.prompt.slice(0, 400)}>{r.title}</div></td>
            {#if !project}<td>
                <button class="link" onclick={() => app.go("project", r.project)}>{app.name(r.project)}</button>
              </td>{/if}
            <td>{agent(r.what)?.name ?? r.what}</td>
            <td class="small-text state">
              {#if running}<span class="good">{app.status(r)}</span>, {duration(
                  Math.max(0, Math.round(Date.now() / 1000 - r.started)),
                )}
              {:else}<span class="muted">{ago(r.started)}</span>{/if}
            </td>
            <td>
              <div class="row acts">
                {#if running}<button class="small" onclick={() => app.show(r, true)}>
                    <Icon name="terminal" size={14} />Show
                  </button>
                {:else}
                  {#if agent(r.what)?.resume.length}<button
                      class="small"
                      use:tip={agent(r.what)!.resume.includes("{session}")
                        ? "Continue this conversation"
                        : "Continues the agent's latest session in this folder"}
                      onclick={() => app.launch("run_resume", { id: r.id })}
                    >
                      <Icon name="play" size={13} />Resume
                    </button>{/if}
                {/if}
                <button
                  class="small"
                  use:tip={"New session with the same agent, options and prompt"}
                  onclick={() =>
                    (app.starting = {
                      project: r.project,
                      agent: r.what,
                      args: r.args,
                      prompt: r.prompt,
                      title: r.title,
                      items: r.items,
                    })}
                >
                  <Icon name="repeat" size={14} />Repeat
                </button>
                <button
                  class="plain small icon"
                  aria-label="Save as preset"
                  use:tip={"Save as preset"}
                  onclick={() => preset(r)}
                >
                  <Icon name="star" size={14} />
                </button>
                <button class="plain small icon" aria-label="Rename" use:tip={"Rename"} onclick={() => rename(r)}>
                  <Icon name="edit" size={14} />
                </button>
                <button
                  class="plain small icon"
                  aria-label="Remove"
                  use:tip={"Remove"}
                  disabled={running}
                  onclick={() => remove(r)}
                >
                  <Icon name="trash" size={14} />
                </button>
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{:else}
  <div class="panel empty">
    <p>No sessions yet. Every agent you start here is saved, so you can resume it or repeat it with the same prompt.</p>
    <button class="primary" onclick={() => (app.starting = { project })}><Icon name="agent" />Start agent</button>
  </div>
{/if}

<style>
  .name {
    max-width: 0;
    width: 45%;
    font-weight: 530;
  }
  .state {
    white-space: nowrap;
  }
  .acts {
    justify-content: flex-end;
    gap: 4px;
  }
  .sr {
    position: absolute;
    clip-path: inset(50%);
  }
</style>
