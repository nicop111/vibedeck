<script lang="ts">
  import { ago, plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import ProjectLinks from "../lib/ProjectLinks.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip";

  let search = $state("");
  let sort = $state("recent");
  const shown = $derived(
    app.projects
      .filter((p) =>
        `${p.name} ${p.description} ${p.technologies.join(" ")}`.toLowerCase().includes(search.toLowerCase()),
      )
      .toSorted((a, b) =>
        sort === "name" ? a.name.localeCompare(b.name) : (b.last_commit?.time ?? 0) - (a.last_commit?.time ?? 0),
      ),
  );
  const missing = $derived(
    [!app.env.gitleaks && "gitleaks (secret scans and hooks)", !app.env.just && "just (builds)"].filter(Boolean),
  );
</script>

<div class="page stack">
  <header class="row wrap">
    <h1 class="grow">Projects</h1>
    {#if app.projects.length}
      <input class="search" type="search" placeholder="Search" aria-label="Search projects" bind:value={search} />
      <select class="sort" aria-label="Sort by" bind:value={sort}>
        <option value="recent">Last commit</option><option value="name">Name</option>
      </select>
    {/if}
    <button onclick={() => app.go("import")}><Icon name="import" />Import</button>
    <button class="primary" onclick={() => app.go("new")}><Icon name="plus" />New project</button>
  </header>

  {#if app.loaded && missing.length}<p class="notice">
      Not installed: {missing.join(", ")}. These features need them.
    </p>{/if}

  {#if app.loaded && !app.projects.length}
    <div class="panel empty">
      <h2>No projects yet</h2>
      <p>Import the repositories you already have, or create a new project with a guided setup.</p>
      <div class="row">
        <button onclick={() => app.go("import")}>Import projects</button><button
          class="primary"
          onclick={() => app.go("new")}
        >
          New project
        </button>
      </div>
    </div>
  {/if}

  <div class="cards">
    {#each shown as p (p.path)}
      {@const runs = app.runsIn(p.path)}
      {@const outside = app.outside.filter((c) => c.cwd === p.path || c.cwd.startsWith(`${p.path}/`)).length}
      {@const bad = p.checks.filter((c) => !c.ok)}
      <article class="panel">
        <div class="row">
          <button class="link title ellipsis" onclick={() => app.go("project", p.path)}>{p.name}</button>
          <span class="grow"></span>
          <ProjectLinks project={p} />
          <button
            class="plain small icon"
            aria-label="Remove {p.name} from vibedeck"
            use:tip={"Remove from vibedeck"}
            onclick={() => app.removeProject(p)}
          >
            <Icon name="x" />
          </button>
        </div>
        {#if !p.exists}
          <p class="bad small-text">The folder no longer exists.</p>
        {:else}
          <p class="muted small-text desc">{p.description || p.technologies.join(", ") || "No description"}</p>
          <div class="progress">
            {#if p.items}
              <div class="bar" role="img" aria-label="{p.done} of {p.items} roadmap items done">
                <i style:width="{(p.done / p.items) * 100}%"></i>
              </div>
              <div class="row small-text">
                <span class="grow ellipsis">{p.current ?? "All milestones done"}</span><span class="muted num">
                  {p.done} / {p.items}
                </span>
              </div>
            {:else}<span class="muted small-text">No roadmap items</span>{/if}
          </div>
          <dl class="small-text">
            <dt>Agents</dt>
            <dd>
              {#if runs.length + outside}<span class="good">
                  {plural(runs.filter((r) => r.kind === "agent").length + outside, "agent")} running
                </span>{:else}None{/if}
            </dd>
            <dt>Commit</dt>
            <dd class="ellipsis" use:tip={p.last_commit?.subject ?? ""}>
              {p.last_commit ? `${ago(p.last_commit.time)}: ${p.last_commit.subject}` : "None yet"}
            </dd>
            <dt>Git</dt>
            <dd class="ellipsis">
              {#if p.git}{p.git.branch}{p.git.changed ? `, ${plural(p.git.changed, "change")}` : ", clean"}{p.git.ahead
                  ? `, ${p.git.ahead} to push`
                  : ""}{p.git.behind ? `, ${p.git.behind} to pull` : ""}{:else}No repository{/if}
            </dd>
            <dt>Build</dt>
            <dd class="ellipsis">
              {#if p.last_build}<span
                  class={p.last_build.ended === null ? "" : p.last_build.exit_code === 0 ? "good" : "bad"}
                >
                  {p.last_build.title}
                  {p.last_build.ended === null ? "running" : p.last_build.exit_code === 0 ? "succeeded" : "failed"}
                </span>, {ago(p.last_build.started)}{:else}None yet{/if}
            </dd>
            {#if p.coverage !== null}<dt>Tests</dt>
              <dd>{p.coverage.toFixed(0)}% of lines covered</dd>{/if}
          </dl>
          {#if p.config_error}<button class="link bad small-text" onclick={() => app.go("project", p.path, "setup")}>
              vibedeck.toml has an error
            </button>
          {:else if bad.length}<button
              class="link small-text"
              use:tip={bad.map((c) => `${c.name}: ${c.hint}`).join("\n")}
              onclick={() => app.go("project", p.path, "setup")}
            >
              Set up {plural(bad.length, "missing part")}
            </button>{/if}
        {/if}
      </article>
    {/each}
  </div>
</div>

<style>
  .search {
    max-width: 200px;
  }
  .sort {
    width: auto;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));
    gap: 14px;
  }
  article {
    padding: 14px 16px;
    display: grid;
    gap: 10px;
    align-content: start;
    min-width: 0;
  }
  article .row {
    gap: 2px;
    min-width: 0;
  }
  .title {
    font-size: 16px;
    font-weight: 620;
    color: var(--ink);
    min-width: 0;
    display: block;
  }
  article > .link {
    justify-self: start;
  }
  .desc {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .progress {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--sunken);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    border-radius: 3px;
  }
  dl {
    display: grid;
    grid-template-columns: 54px minmax(0, 1fr);
    gap: 3px 8px;
    margin: 0;
  }
  dt {
    color: var(--ink-2);
  }
  dd {
    margin: 0;
  }
</style>
