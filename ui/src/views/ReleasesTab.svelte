<script lang="ts">
  import BuiltFiles from "../lib/BuiltFiles.svelte";
  import {
    call,
    type Config,
    type Deployment,
    type NextRelease,
    type Recipes,
    type Release,
    type ReleaseInfo,
    type Target,
    type Tests,
  } from "../lib/api";
  import { ago, dateTime, plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import Modal from "../lib/Modal.svelte";
  import { app } from "../lib/state.svelte";
  import { tip } from "../lib/tip";

  let { project }: { project: string } = $props();
  let info = $state<ReleaseInfo | null>(null);
  let next = $state<NextRelease | null>(null);
  let releases = $state<Release[] | null>(null);
  let offline = $state("");
  let targets = $state<Deployment[]>([]);
  let recipes = $state<Recipes | null>(null);
  let tests = $state<Tests | null>(null);
  let chosen = $state<string[]>([]);
  let tag = $state("");
  let notes = $state("");
  let draft = $state(false);
  let prerelease = $state(false);
  let touched = $state(false);
  let edit = $state<{ old: string; target: Target } | null>(null);
  let all = $state(false);

  $effect(() => {
    void app.version;
    void app.try(call<ReleaseInfo>("release_info", { project })).then((r) => {
      if (r) {
        info = r;
        chosen = chosen.filter((c) => r.files.some((f) => f.path === c));
      }
    });
    void app.try(call<NextRelease>("release_next", { project })).then((n) => {
      if (!n) return;
      next = n;
      if (!touched) {
        tag = n.suggestions[0] ?? "";
        notes = n.notes;
      }
    });
    void app.try(call<Deployment[]>("deployments", { project })).then((d) => d && (targets = d));
    call<Recipes>("recipes", { project })
      .then((r) => (recipes = r))
      .catch(() => {});
    call<Tests>("tests", { project })
      .then((t) => (tests = t))
      .catch(() => {});
  });
  async function loadReleases() {
    releases ??= (await app.try(call<Release[]>("release_list", { project, online: false }))) ?? [];
    try {
      releases = await call<Release[]>("release_list", { project, online: true });
      offline = "";
    } catch (e) {
      offline = String(e);
    }
  }
  // The online list uses the network, so it is loaded once and after a release step, not on every refresh.
  const steps = $derived(
    app.terms.filter((t) => t.run.project === project && t.run.what.startsWith("release:") && !t.running).length,
  );
  $effect(() => {
    void steps;
    void loadReleases();
  });

  const head = $derived(app.current?.last_commit?.short ?? "");
  const tagged = $derived(releases?.find((r) => r.tag === tag));
  const tested = $derived(
    tests?.last_test && tests.last_test.exit_code === 0 && !!head && tests.last_test.commit.startsWith(head),
  );
  const checks = $derived(
    info
      ? [
          { ok: !info.dirty, yes: "All changes are committed", no: "There are uncommitted changes" },
          { ok: !!tested, yes: "Tests passed on this commit", no: "Tests have not passed on this commit" },
          ...(info.remote ? [{ ok: info.pushed, yes: "The commit is pushed", no: "The commit is not pushed" }] : []),
        ]
      : [],
  );

  async function step(action: string, title: string, body: string, act = "Run") {
    const args = { project, action, draft: { tag, notes, files: chosen, draft, prerelease } };
    const code = await app.try(call<string>("release_preview", args));
    if (!code || !(await app.confirm({ title, body, code, action: act }))) return;
    if (await app.launch("run_release", args)) touched = false;
  }
  async function deploy(d: Deployment) {
    const code = await app.try(call<string>("recipe_show", { project, recipe: d.target.recipe }));
    if (code === undefined) return;
    const warn = checks.filter((c) => !c.ok).map((c) => c.no);
    if (
      await app.confirm({
        title: `Deploy ${head} to ${d.target.name}?`,
        body: warn.length ? `Note: ${warn.join(". ")}.` : "This runs:",
        code,
        action: "Deploy",
      })
    )
      await app.launch("run_deploy", { project, target: d.target.name });
  }
  async function saveTargets(change: (t: Target[]) => Target[]) {
    const config = await app.try(call<Config | null>("config_get", { project }));
    if (config === undefined) return false;
    if (!config) {
      app.toast("Set up the project first, then add deploy targets.", true);
      return false;
    }
    config.deploy = change(config.deploy);
    if ((await app.try(call("config_save", { project, config }))) === undefined) return false;
    app.version++;
    return true;
  }
  const sign = $derived(recipes?.all.some((r) => r.name === "sign"));
  const quote = (s: string) => `'${s.replaceAll("'", `'\\''`)}'`;
</script>

<section class="stack tight">
  <div class="row">
    <div class="grow"><h2>Deployments</h2></div>
    <button
      onclick={() =>
        (edit = {
          old: "",
          target: {
            name: "",
            recipe: recipes?.all.find((r) => r.name.includes("deploy"))?.name ?? "",
            args: "",
            url: "",
          },
        })}
    >
      <Icon name="plus" />Add target
    </button>
  </div>
  {#if targets.length}
    <div class="targets">
      {#each targets as d (d.target.name)}
        {@const on = app.runsIn(project).find((r) => r.kind === "deploy" && r.what === d.target.name)}
        <div class="panel pad stack tight">
          <div class="row">
            <h3 class="grow ellipsis">{d.target.name}</h3>
            {#if d.target.url}<button
                class="plain small icon"
                aria-label="Open {d.target.name}"
                use:tip={d.target.url}
                onclick={() => app.try(call("project_open", { project, target: "deployment", path: d.target.name }))}
              >
                <Icon name="globe" />
              </button>{/if}
            <button
              class="plain small icon"
              aria-label="Edit {d.target.name}"
              onclick={() => (edit = { old: d.target.name, target: { ...d.target } })}
            >
              <Icon name="edit" size={14} />
            </button>
          </div>
          <div class="small-text">
            {#if d.current}<div><code>{d.current.commit}</code> since {ago(d.current.started)}</div>
              <div class={d.behind ? "warn" : d.behind === 0 ? "good" : "muted"}>
                {d.behind === null
                  ? "This commit is no longer in the repository"
                  : d.behind
                    ? `${plural(d.behind, "commit")} behind`
                    : "Up to date"}
              </div>
            {:else}<div class="muted">Never deployed from here</div>{/if}
            {#if d.last && d.last.id !== d.current?.id && !on}<button
                class="link bad"
                onclick={() => app.show(d.last!, false)}
              >
                The last attempt failed, {ago(d.last.started)}
              </button>{/if}
          </div>
          <button class={on ? "" : "primary"} onclick={() => (on ? app.show(on, true) : deploy(d))}>
            {on ? "Deploying, show output" : "Deploy"}
          </button>
        </div>{/each}
    </div>
  {:else}<p class="muted">
      A target is a place this project is deployed to, such as a server, a website or a phone. Each one runs a command
      from the justfile.
    </p>{/if}
</section>

{#if info && next}
  <section class="stack tight">
    <h2>Next release</h2>
    <div class="panel pad stack">
      <div class="row wrap checks">
        {#each checks as c (c.yes)}<span class={c.ok ? "good" : "warn"}>
            <Icon name={c.ok ? "check" : "warn"} />
            {c.ok ? c.yes : c.no}
          </span>{/each}
      </div>
      <details>
        <summary>
          {plural(next.commits.length, "commit")}
          {next.last ? `since ${next.last}` : "in total, nothing released yet"}{next.items.length
            ? `, ${plural(next.items.length, "roadmap item")} finished`
            : ""}
        </summary>
        <div class="log">
          {#each next.commits as c (c.hash)}<div class="row small-text">
              <code>{c.short}</code><span class="grow ellipsis">{c.subject}</span><span class="muted">
                {ago(c.time)}
              </span>
            </div>{/each}
        </div>
      </details>
      <div class="two">
        <div class="stack">
          <label class="field">
            <span>Version tag</span><input
              class="mono"
              list="tags"
              bind:value={tag}
              oninput={() => (touched = true)}
              placeholder="v1.0.0"
            />
          </label>
          <div class="row wrap">
            {#each next.suggestions as s (s)}<button
                class="small mono"
                aria-pressed={tag === s}
                onclick={() => (tag = s)}
              >
                {s}
              </button>{/each}
          </div>
          {#if info.version && tag && tag !== info.version && info.version.split(".").length === 3}<p
              class="warn small-text"
            >
              The project files still say {info.version}. Change the version there and build again, so that both match.
            </p>{/if}
        </div>
        <label class="field">
          <span>Release notes</span><textarea rows="6" bind:value={notes} oninput={() => (touched = true)}></textarea>
        </label>
      </div>
      <div class="stack tight">
        <h3>Files</h3>
        <BuiltFiles {project} {info} bind:chosen />
        {#if sign}<div>
            <button
              disabled={chosen.length !== 1}
              onclick={() => app.launch("run_recipe", { project, recipe: "sign", args: quote(chosen[0]!) })}
            >
              Sign selected file
            </button>
          </div>{/if}
      </div>
      {#if info.github && info.remote}<div class="row wrap opts">
          <label class="check"><input type="checkbox" bind:checked={draft} />Save as a draft only</label><label
            class="check"
          >
            <input type="checkbox" bind:checked={prerelease} />Mark as a pre-release
          </label>
        </div>{/if}
      <div class="row wrap">
        {#if info.remote && !info.pushed}<button
            onclick={() => step("push", "Push to the remote?", "Uploads your new commits.", "Push")}
          >
            Push commits
          </button>{/if}
        {#if info.github && !info.remote}<button
            disabled={!info.gh}
            onclick={() =>
              step(
                "create",
                "Create the GitHub repository?",
                "This uploads all commits of the current branch. Scan the history for secrets first.",
                "Create",
              )}
          >
            <Icon name="globe" />Create GitHub repository
          </button>{/if}
        <span class="grow"></span>
        {#if info.github && !info.gh}<span class="muted small-text">
            Publishing on GitHub needs the <code>gh</code> command.
          </span>{/if}
        {#if !tagged}<button
            class={info.github && info.remote ? "" : "primary"}
            disabled={!tag}
            onclick={() =>
              step(
                "tag",
                `Create the tag ${tag}?`,
                "Marks the current commit as this version, in this repository only.",
                "Create tag",
              )}
          >
            Create tag only
          </button>
        {:else if info.remote && !tagged.github}<button
            onclick={() =>
              step(
                "push-tag",
                `Push the tag ${tag}?`,
                "Everyone with access to the repository can see it.",
                "Push tag",
              )}
          >
            Push tag
          </button>{/if}
        {#if info.github && info.remote}<button
            class="primary"
            disabled={!tag || !info.pushed || !info.gh || !!tagged?.github}
            onclick={() =>
              step(
                "release",
                `Publish ${tag} on GitHub?`,
                `${draft ? "Only people who can edit the repository see a draft." : "Everyone with access to the repository can see it."} ${chosen.length ? `${plural(chosen.length, "file")} will be attached.` : "No build files are selected."}`,
                draft ? "Save draft" : "Publish",
              )}
          >
            {draft ? "Save draft" : "Publish on GitHub"}
          </button>{/if}
      </div>
    </div>
  </section>
{/if}

<section class="stack tight">
  <h2>Releases</h2>
  {#if offline}<p class="notice">GitHub could not be reached, so only local tags are shown. {offline}</p>{/if}
  {#if releases?.length}
    <div class="panel">
      <table>
        <tbody>
          {#each all ? releases : releases.slice(0, 10) as r (r.tag)}
            <tr>
              <td><strong class="mono">{r.tag}</strong></td><td class="mono muted">{r.commit}</td>
              <td>
                {r.github === "release"
                  ? "Published"
                  : r.github === "prerelease"
                    ? "Pre-release"
                    : r.github === "draft"
                      ? "Draft"
                      : "Tag only"}{r.local ? "" : ", not fetched"}
              </td>
              <td class="muted" use:tip={dateTime(r.time)}>{ago(r.time)}</td>
              <td class="num">
                {#if r.github && r.github !== "draft"}<button
                    class="small"
                    onclick={() => app.try(call("project_open", { project, target: "release", path: r.tag }))}
                  >
                    <Icon name="globe" size={14} />Open
                  </button>{/if}
              </td>
            </tr>{/each}
        </tbody>
      </table>
    </div>
    {#if releases.length > 10}<button class="link" onclick={() => (all = !all)}>
        {all ? "Show fewer" : `Show all ${releases.length}`}
      </button>{/if}
  {:else if releases}<p class="muted">No releases yet.</p>{/if}
</section>

{#if edit}
  <Modal title={edit.old ? `Edit ${edit.old}` : "Add deploy target"} onclose={() => (edit = null)}>
    <div class="stack">
      <label class="field"><span>Name</span><input bind:value={edit.target.name} placeholder="Production" /></label>
      <label class="field">
        <span>Command that deploys</span><select bind:value={edit.target.recipe}>
          <option value="" disabled>Choose from the justfile</option>{#each recipes?.all ?? [] as r (r.name)}<option
              value={r.name}
            >
              {r.name}{r.doc ? `: ${r.doc}` : ""}
            </option>{/each}
        </select>
      </label>
      <label class="field"><span>Arguments (optional)</span><input class="mono" bind:value={edit.target.args} /></label>
      <label class="field">
        <span>Web address (optional)</span><input bind:value={edit.target.url} placeholder="https://" />
      </label>
      <p class="muted small-text">
        Keep passwords and tokens out of these fields. They are saved in vibedeck.toml, which is committed. No deploy
        command yet? <button
          class="link"
          onclick={() => {
            edit = null;
            app.starting = {
              project,
              title: "Set up deployment",
              prompt:
                "Add a `deploy` recipe to the justfile for this project. Ask me first where and how it should be deployed. Read credentials from the environment or a git-ignored .env, never from tracked files. Do not deploy anything yourself.",
            };
          }}
        >
          Let an agent write one
        </button>
      </p>
    </div>
    {#snippet footer()}
      {#if edit!.old}<button
          class="danger"
          onclick={async () => {
            const old = edit!.old;
            if (await saveTargets((t) => t.filter((x) => x.name !== old))) edit = null;
          }}
        >
          Remove
        </button>{/if}<span class="grow"></span>
      <button onclick={() => (edit = null)}>Cancel</button>
      <button
        class="primary"
        disabled={!edit!.target.name.trim() || !edit!.target.recipe}
        onclick={async () => {
          const { old, target } = $state.snapshot(edit!);
          target.name = target.name.trim();
          if (await saveTargets((t) => (old ? t.map((x) => (x.name === old ? target : x)) : [...t, target])))
            edit = null;
        }}
      >
        Save
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  section {
    margin-bottom: 10px;
  }
  .targets {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 12px;
  }
  .checks {
    gap: 6px 22px;
  }
  .checks span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 18px;
  }
  .opts {
    gap: 8px 20px;
  }
  summary {
    cursor: pointer;
    font-weight: 550;
  }
  .log {
    margin-top: 8px;
    max-height: 220px;
    overflow: auto;
    display: grid;
    gap: 3px;
  }
  button[aria-pressed="true"] {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
</style>
