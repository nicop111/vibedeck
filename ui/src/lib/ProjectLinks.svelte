<script lang="ts">
  import { call, type Project } from "./api";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { tip } from "./tip";
  let { project, labels = false }: { project: Project; labels?: boolean } = $props();
  const open = (target: string) => app.try(call("project_open", { project: project.path, target }));
  const host = $derived(
    project.git?.web
      ? new URL(project.git.web).hostname
          .replace(/^www\./, "")
          .replace("github.com", "GitHub")
          .replace("gitlab.com", "GitLab")
      : "",
  );
</script>

{#if project.git?.web}
  <button
    class={labels ? "" : "plain small icon"}
    aria-label="Open on {host}"
    use:tip={project.git.web}
    onclick={() => open("remote")}
  >
    <Icon name="globe" />{labels ? host : ""}
  </button>
{/if}
{#if app.env.vscode}
  <button
    class={labels ? "" : "plain small icon"}
    aria-label="Open in VS Code"
    use:tip={labels ? "" : "Open in VS Code"}
    onclick={() => open("vscode")}
  >
    <Icon name="code" />{labels ? "VS Code" : ""}
  </button>
{/if}
<button
  class={labels ? "" : "plain small icon"}
  aria-label="Open folder"
  use:tip={labels ? "" : "Open folder"}
  onclick={() => open("folder")}
>
  <Icon name="folder" />{labels ? "Folder" : ""}
</button>
