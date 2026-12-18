<script lang="ts">
  import { call, type Preset } from "../lib/api";
  import { ago } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import SessionList from "../lib/SessionList.svelte";
  import { app } from "../lib/state.svelte";
  let presets = $state<Preset[]>([]);
  $effect(() => {
    void app.starting;
    void call<Preset[]>("presets").then((p) => (presets = p));
  });
  async function remove(p: Preset) {
    if (await app.confirm({ title: `Delete the preset "${p.name}"?`, action: "Delete", danger: true })) {
      await app.try(call("preset_delete", { id: p.id }));
      presets = await call("presets");
    }
  }
</script>

<div class="page stack">
  <header class="row">
    <h1 class="grow">Agents</h1>
    <button class="primary" onclick={() => (app.starting = {})}><Icon name="plus" />Start agent</button>
  </header>

  {#if app.outside.length}
    <section class="stack tight">
      <h2>Running outside vibedeck</h2>
      <div class="panel">
        <table>
          <tbody>
            {#each app.outside as c (c.pid)}
              <tr>
                <td>{c.name || "Claude Code session"}</td><td class="mono muted">
                  {c.cwd.replace(app.env.home, "~")}
                </td><td class={c.status === "busy" ? "good" : ""}>
                  {c.status === "busy" ? "working" : c.status === "idle" ? "waiting for you" : c.status}
                </td><td class="muted num">{ago(c.started)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}

  {#if presets.length}
    <section class="stack tight">
      <h2>Presets</h2>
      <div class="presets">
        {#each presets as p (p.id)}
          <div class="panel row">
            <div class="grow">
              <div class="ellipsis name">{p.name}</div>
              <div class="ellipsis muted small-text">{p.prompt || "No prompt"}</div>
            </div>
            <button
              class="small"
              onclick={() => (app.starting = { agent: p.agent, args: p.args, prompt: p.prompt, title: p.name })}
            >
              <Icon name="play" size={13} />Use
            </button>
            <button class="plain small icon" aria-label="Delete {p.name}" onclick={() => remove(p)}>
              <Icon name="trash" size={14} />
            </button>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <section class="stack tight">
    <h2>Sessions</h2>
    <SessionList />
  </section>
</div>

<style>
  .presets {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(290px, 1fr));
    gap: 10px;
  }
  .presets .panel {
    padding: 10px 8px 10px 14px;
  }
  .name {
    font-weight: 560;
  }
</style>
