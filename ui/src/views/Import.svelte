<script lang="ts">
  import { call, pickFolder } from "../lib/api";
  import { plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import { app } from "../lib/state.svelte";
  let dir = $state("");
  let found = $state<{ path: string; known: boolean }[] | null>(null);
  let chosen = $state<string[]>([]);
  $effect(() => {
    if (!dir && app.env.home)
      void call<string | null>("setting_get", { key: "folder" }).then((f) => (dir ||= f ?? app.env.home));
  });

  async function search() {
    found = (await app.try(call<{ path: string; known: boolean }[]>("discover", { dir }))) ?? null;
    chosen = (found ?? []).filter((f) => !f.known).map((f) => f.path);
    if (found) void call("setting_set", { key: "folder", value: dir });
  }
  async function choose() {
    const d = await pickFolder("Folder with your projects", dir);
    if (d) {
      dir = d;
      await search();
    }
  }
  async function add() {
    if ((await app.try(call("project_add", { paths: chosen }))) === undefined) return;
    await app.refresh();
    if (chosen.length === 1) return app.go("project", chosen[0], "setup");
    app.toast(`${plural(chosen.length, "project")} added. Open "Set up" on a card to add the missing files.`);
    app.go("overview");
  }
</script>

<div class="page stack narrow">
  <div>
    <h1>Import projects</h1>
    <p class="muted">
      Finds git repositories in a folder. Adding them to the list changes no files. In the setup of each project you
      review the standard files, then an agent can move existing plans into them.
    </p>
  </div>
  <form
    class="row"
    onsubmit={(e) => {
      e.preventDefault();
      void search();
    }}
  >
    <input class="mono" aria-label="Folder" bind:value={dir} /><button type="button" onclick={choose}>
      <Icon name="folder" />Choose
    </button><button class="primary" disabled={!dir}>Search</button>
  </form>
  {#if found}
    {#if found.length}
      <div class="panel">
        {#each found as f (f.path)}
          <label class="check">
            <input
              type="checkbox"
              disabled={f.known}
              checked={f.known || chosen.includes(f.path)}
              onchange={() =>
                (chosen = chosen.includes(f.path) ? chosen.filter((c) => c !== f.path) : [...chosen, f.path])}
            />
            <strong>{f.path.split("/").pop()}</strong><span class="muted mono ellipsis grow">
              {f.path.replace(app.env.home, "~")}
            </span>{#if f.known}<span class="muted small-text">Already added</span>{/if}
          </label>
        {/each}
      </div>
      <div class="row">
        <span class="grow"></span><button class="primary" disabled={!chosen.length} onclick={add}>
          Add {plural(chosen.length, "project")}
        </button>
      </div>
    {:else}<div class="panel empty"><p>No git repositories in this folder or two levels below it.</p></div>{/if}
  {/if}
</div>

<style>
  .narrow {
    max-width: 760px !important;
  }
  .panel label {
    padding: 10px 14px;
    border-bottom: 1px solid var(--line);
  }
  .panel label:last-child {
    border: 0;
  }
</style>
