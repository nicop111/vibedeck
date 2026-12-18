<script lang="ts">
  import { call, pickFolder, type Config } from "../lib/api";
  import ConfigForm from "../lib/ConfigForm.svelte";
  import Icon from "../lib/Icon.svelte";
  import { app } from "../lib/state.svelte";
  let config = $state<Config>({
    name: "",
    description: "",
    platforms: ["linux"],
    technologies: [],
    license: "",
    versioning: { scheme: "date-hash" },
    signing: { method: "none", key: "", alias: "" },
    github: { enabled: false, visibility: "private" },
    progress: { method: "both", path: "docs/progress", extra: [] },
    artifacts: { paths: [], outputs: [] },
    secrets: { allow: [] },
    coverage: { reports: [] },
    deploy: [],
    recipes: {},
  });
  let parent = $state("");
  let idea = $state("");
  let commit = $state(true);
  let talk = $state(true);
  let busy = $state(false);
  $effect(() => {
    if (!parent && app.env.home)
      void call<string | null>("setting_get", { key: "folder" }).then(
        (f) => (parent ||= f ?? app.projects[0]?.path.replace(/\/[^/]+$/, "") ?? app.env.home),
      );
  });
  async function create() {
    busy = true;
    const r = await app.try(
      call<{ path: string; prompt: string; warning: string | null }>("project_create", {
        new: { parent, config, idea, commit },
      }),
    );
    busy = false;
    if (!r) return;
    void call("setting_set", { key: "folder", value: parent });
    if (r.warning) app.toast(r.warning, true);
    await app.refresh();
    app.go("project", r.path, "roadmap");
    if (talk) app.starting = { project: r.path, prompt: r.prompt, title: "Plan the project" };
  }
</script>

<div class="page stack narrow">
  <div>
    <h1>New project</h1>
    <p class="muted">These choices create the standard files. Everything can be changed later.</p>
  </div>
  <div class="panel pad stack">
    <label class="field">
      <span>What do you want to build?</span><textarea
        rows="4"
        bind:value={idea}
        placeholder="Describe the idea. The agent discusses it with you and writes the roadmap."></textarea>
    </label>
    <ConfigForm bind:config isNew />
    <label class="field">
      <span>Create in</span><span class="row">
        <input class="mono" bind:value={parent} /><button
          onclick={async () => (parent = (await pickFolder("Where to create the project", parent)) ?? parent)}
        >
          <Icon name="folder" />Choose
        </button>
      </span>
    </label>
    <label class="check"><input type="checkbox" bind:checked={commit} />Make the first commit</label>
    <label class="check"><input type="checkbox" bind:checked={talk} />Then discuss the project with an agent</label>
  </div>
  <div class="row">
    <span class="grow"></span><button onclick={() => app.go("overview")}>Cancel</button><button
      class="primary"
      disabled={!config.name || !parent || busy}
      onclick={create}
    >
      {busy ? "Creating…" : "Create project"}
    </button>
  </div>
</div>

<style>
  .narrow {
    max-width: 860px !important;
  }
</style>
