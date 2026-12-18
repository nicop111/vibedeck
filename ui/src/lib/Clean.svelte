<script lang="ts">
  import { call, type Cleaned, type Recipes, type Usage } from "./api";
  import { bytes, plural } from "./format";
  import Modal from "./Modal.svelte";
  import { app } from "./state.svelte";

  let { targets, onclose }: { targets: { project: string; usage: Usage }[]; onclose: () => void } = $props();
  // Dependencies take long to download again, so they start unselected.
  // svelte-ignore state_referenced_locally
  let chosen = $state(
    new Set(
      targets.flatMap((t) =>
        t.usage.artifacts.filter((a) => !a.blocked && a.kind === "build").map((a) => `${t.project}\n${a.path}`),
      ),
    ),
  );
  let recipe = $state("");
  let source = $state("");
  let useRecipe = $state(false);
  let busy = $state(false);
  const total = $derived(
    targets
      .flatMap((t) => t.usage.artifacts.filter((a) => chosen.has(`${t.project}\n${a.path}`)))
      .reduce((s, a) => s + a.size, 0),
  );

  $effect(() => {
    if (targets.length !== 1) return;
    const project = targets[0]!.project;
    void call<Recipes>("recipes", { project })
      .then(async (r) => {
        const name = r.standard.find((s) => s.name === "clean")?.recipe;
        if (name) {
          source = await call<string>("recipe_show", { project, recipe: name });
          recipe = name;
        }
      })
      .catch(() => {});
  });

  function toggle(key: string) {
    const s = new Set(chosen);
    if (!s.delete(key)) s.add(key);
    chosen = s;
  }

  async function clean() {
    busy = true;
    if (useRecipe && recipe) {
      const code = await app.recipeDone(targets[0]!.project, recipe);
      if (code !== 0) {
        busy = false;
        if (code !== undefined) app.toast(`just ${recipe} failed, so nothing else was deleted`, true);
        return;
      }
    }
    let freed = 0;
    for (const t of targets) {
      const paths = t.usage.artifacts.filter((a) => chosen.has(`${t.project}\n${a.path}`)).map((a) => a.path);
      if (!paths.length) continue;
      const r = await app.try(call<Cleaned[]>("disk_clean", { project: t.project, paths }));
      for (const c of r ?? []) {
        freed += c.freed;
        // The recipe may already have removed the folder.
        if (c.error && !(useRecipe && c.error.endsWith("not a folder"))) app.toast(c.error, true);
      }
    }
    app.toast(`${bytes(useRecipe ? total : freed)} freed`);
    app.version++;
    onclose();
  }
</script>

<Modal title="Clean build artifacts" width={640} onclose={() => !busy && onclose()}>
  <div class="stack">
    <p class="muted">Only folders that git ignores and that a build can recreate are listed.</p>
    {#each targets as t (t.project)}
      <div class="stack tight">
        {#if targets.length > 1}<h3>{app.name(t.project)}</h3>{/if}
        {#each t.usage.artifacts as a (a.path)}
          {@const key = `${t.project}\n${a.path}`}
          <label class="check">
            <input
              type="checkbox"
              disabled={!!a.blocked || busy}
              checked={chosen.has(key)}
              onchange={() => toggle(key)}
            />
            <span class="grow">
              <span class="mono">{a.path}</span>
              {#if a.blocked}<span class="small-text warn">
                  ({a.blocked.split(": ").pop()})
                </span>{:else if a.kind === "dependencies"}<span class="small-text muted">
                  (dependencies, must be installed again)
                </span>{/if}
            </span>
            <span class="num">{bytes(a.size)}</span>
          </label>
        {:else}<p class="muted">Nothing to clean.</p>{/each}
      </div>
    {/each}
    {#if recipe}
      <div class="stack tight">
        <label class="check">
          <input type="checkbox" bind:checked={useRecipe} disabled={busy} /><span>
            Also run the project's <code>just {recipe}</code> first
          </span>
        </label>
        {#if useRecipe}<pre class="notice">{source}</pre>{/if}
      </div>
    {/if}
  </div>
  {#snippet footer()}
    <span class="grow muted">{plural(chosen.size, "folder")}, {bytes(total)}</span>
    <button disabled={busy} onclick={onclose}>Cancel</button>
    <button class="danger" disabled={busy || (!chosen.size && !useRecipe)} onclick={clean}>
      {busy ? "Cleaning…" : `Delete ${bytes(total)}`}
    </button>
  {/snippet}
</Modal>
