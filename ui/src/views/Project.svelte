<script lang="ts">
  import type { Project } from "../lib/api";
  import { call } from "../lib/api";
  import { plural } from "../lib/format";
  import Icon, { type IconName } from "../lib/Icon.svelte";
  import ProjectLinks from "../lib/ProjectLinks.svelte";
  import SessionList from "../lib/SessionList.svelte";
  import { app, type Tab } from "../lib/state.svelte";
  import BuildTab from "./BuildTab.svelte";
  import DiskTab from "./DiskTab.svelte";
  import InstructionsTab from "./InstructionsTab.svelte";
  import NotesTab from "./NotesTab.svelte";
  import ProgressTab from "./ProgressTab.svelte";
  import ReleasesTab from "./ReleasesTab.svelte";
  import RoadmapTab from "./RoadmapTab.svelte";
  import SecretsTab from "./SecretsTab.svelte";
  import SetupTab from "./SetupTab.svelte";
  import TestsTab from "./TestsTab.svelte";

  let { project }: { project: Project } = $props();
  const tabs: [Tab, IconName, string][] = [
    ["roadmap", "grid", "Roadmap"],
    ["agents", "agent", "Agents"],
    ["instructions", "edit", "Instructions"],
    ["build", "hammer", "Build"],
    ["tests", "check", "Tests"],
    ["releases", "flag", "Releases"],
    ["progress", "image", "Progress"],
    ["notes", "note", "Notes"],
    ["secrets", "shield", "Secrets"],
    ["disk", "disk", "Disk"],
    ["setup", "settings", "Setup"],
  ];
  const missing = $derived(project.checks.filter((c) => !c.ok).length);
  async function remove() {
    if (
      !(await app.confirm({
        title: `Remove ${project.name} from vibedeck?`,
        body: "Only the entry in this list is removed. The files stay as they are.",
        action: "Remove",
        danger: true,
      }))
    )
      return;
    await app.try(call("project_remove", { project: project.path }));
    app.go("overview");
    await app.refresh();
  }
</script>

<div class="page stack">
  <header class="row wrap">
    <div class="grow">
      <h1>{project.name}</h1>
      <p class="muted small-text ellipsis">
        <span class="mono">{project.path.replace(app.env.home, "~")}</span>{#if project.git}<span class="sep">
            {project.git.branch}{project.git.changed ? `, ${plural(project.git.changed, "change")}` : ", clean"}
          </span>{/if}
      </p>
    </div>
    {#if project.exists}
      <ProjectLinks {project} labels />
      <button onclick={() => app.launch("run_shell", { project: project.path })}>
        <Icon name="terminal" />Terminal
      </button>
      <button class="primary" onclick={() => (app.starting = { project: project.path })}>
        <Icon name="agent" />Start agent
      </button>
    {/if}
  </header>
  {#if !project.exists}
    <div class="panel empty">
      <p>The folder no longer exists.</p>
      <button class="danger" onclick={remove}>Remove from list</button>
    </div>
  {:else}
    <div class="tabs" role="tablist">
      {#each tabs as [t, icon, label] (t)}
        <button class="plain" role="tab" aria-selected={app.tab === t} onclick={() => (app.tab = t)}>
          <Icon name={icon} size={15} />{label}{#if t === "setup" && missing}<span class="chip">{missing}</span>{/if}
        </button>
      {/each}
    </div>
    {#if app.tab === "roadmap"}<RoadmapTab project={project.path} />
    {:else if app.tab === "agents"}<SessionList project={project.path} />
    {:else if app.tab === "instructions"}<InstructionsTab project={project.path} />
    {:else if app.tab === "build"}<BuildTab project={project.path} />
    {:else if app.tab === "tests"}<TestsTab project={project.path} />
    {:else if app.tab === "releases"}<ReleasesTab project={project.path} />
    {:else if app.tab === "progress"}<ProgressTab project={project.path} />
    {:else if app.tab === "notes"}<NotesTab project={project.path} />
    {:else if app.tab === "secrets"}<SecretsTab project={project.path} />
    {:else if app.tab === "disk"}<DiskTab project={project.path} />
    {:else}<SetupTab {project} onremove={remove} />{/if}
  {/if}
</div>

<style>
  .sep {
    margin-left: 12px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    border-bottom: 1px solid var(--line);
    overflow-x: auto;
  }
  .tabs button {
    border-radius: 7px 7px 0 0;
    padding: 0 11px;
    min-height: 36px;
    border-bottom: 2px solid transparent;
    color: var(--ink-2);
  }
  .tabs button[aria-selected="true"] {
    color: var(--ink);
    border-bottom-color: var(--accent);
  }
</style>
