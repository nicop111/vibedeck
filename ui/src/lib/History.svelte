<script lang="ts">
  import { call, type Commit, type CommitDetails, type Entry, type Roadmap } from "./api";
  import { ago, dateTime, plural } from "./format";
  import { app } from "./state.svelte";
  import { tip } from "./tip";

  let {
    project,
    map,
    entries,
    onentry,
  }: { project: string; map: Roadmap | null; entries: Entry[]; onentry: (e: Entry) => void } = $props();
  const PAGE = 100;
  const FILES = 100;
  let limit = $state(PAGE);
  let commits = $state<Commit[] | null>(null);
  let open = $state<string | null>(null);
  let details = $state<CommitDetails | null>(null);

  $effect(() => {
    void app.version;
    void app.try(call<Commit[]>("git_history", { project, limit })).then((c) => c && (commits = c));
  });
  async function toggle(hash: string) {
    details = null;
    open = open === hash ? null : hash;
    if (!open) return;
    const d = await app.try(call<CommitDetails>("git_commit", { project, hash }));
    // Another commit may have been opened in the meantime.
    if (d && open === hash) details = d;
  }
  const has = (list: string[], c: Commit) => list.some((h) => c.hash.startsWith(h));
  const itemsOf = (c: Commit) =>
    (map?.milestones ?? []).flatMap((m) => m.items).filter((i) => i.id && has(i.commits, c));
  const entriesOf = (c: Commit) => entries.filter((e) => has(e.commits, c));
  const days = $derived.by(() => {
    const out: { day: string; commits: Commit[] }[] = [];
    for (const c of commits ?? []) {
      const day = new Date(c.time * 1000).toLocaleDateString(undefined, { dateStyle: "medium" });
      if (out.at(-1)?.day === day) out.at(-1)!.commits.push(c);
      else out.push({ day, commits: [c] });
    }
    return out;
  });
</script>

{#if commits && !commits.length}
  <div class="panel empty"><h2>No commits yet</h2></div>
{/if}

<ol>
  <!-- Dates can repeat, because git sorts by history and not only by time. -->
  {#each days as d (d.commits[0]!.hash)}
    <li>
      <span class="muted small-text date">{d.day}</span>
      <div class="panel">
        {#each d.commits as c (c.hash)}
          <div class="commit">
            <div class="row">
              <button class="plain grow subject" aria-expanded={open === c.hash} onclick={() => toggle(c.hash)}>
                <code class="muted">{c.short}</code><span class="grow">{c.subject}</span>
              </button>
              {#each itemsOf(c) as i (i.id)}<button
                  class="chip item"
                  use:tip={i.title}
                  onclick={() => (app.tab = "roadmap")}
                >
                  {i.id}
                </button>{/each}
              <span class="muted small-text when" use:tip={dateTime(c.time)}>{ago(c.time)}</span>
            </div>
            {#if open === c.hash}
              <div class="detail stack tight">
                {#if details}
                  {#if details.body}<p class="text">{details.body}</p>{/if}
                  <p class="muted small-text">
                    {c.author}, {dateTime(c.time)}. {plural(details.files.length, "file")} changed.
                  </p>
                  {#if entriesOf(c).length}<p class="small-text">
                      Progress: {#each entriesOf(c) as e, n (e.dir)}{n ? ", " : ""}<button
                          class="link"
                          onclick={() => onentry(e)}
                        >
                          {e.title}
                        </button>{/each}
                    </p>{/if}
                  <ul>
                    {#each details.files.slice(0, FILES) as f (f.path)}<li>
                        <span class="mono grow path">{f.path}</span>
                        {#if f.added === null}<span class="muted small-text">binary</span>{:else}<span
                            class="num small-text"
                          >
                            <span class="good">+{f.added}</span> <span class="bad">−{f.removed}</span>
                          </span>{/if}
                      </li>{/each}
                  </ul>
                  {#if details.files.length > FILES}<p class="muted small-text">
                      and {plural(details.files.length - FILES, "more file", "more files")}
                    </p>{/if}
                {:else}<p class="muted small-text">Loading…</p>{/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    </li>
  {/each}
</ol>
{#if (commits?.length ?? 0) >= limit}<button onclick={() => (limit += PAGE)}>Show more</button>{/if}

<style>
  ol,
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  ol {
    display: grid;
    gap: 16px;
  }
  ol > li {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    gap: 16px;
  }
  .date {
    padding-top: 9px;
  }
  .commit {
    padding: 2px 14px 2px 4px;
    border-bottom: 1px solid var(--line);
  }
  .commit:last-child {
    border: 0;
  }
  .subject {
    justify-content: flex-start;
    text-align: left;
    white-space: normal;
    padding: 6px 8px;
    font-weight: 450;
    overflow-wrap: anywhere;
  }
  .item {
    min-height: 0;
    border: 0;
    font-weight: 500;
    flex: none;
  }
  .when {
    flex: none;
    min-width: 100px;
    text-align: right;
  }
  .detail {
    padding: 2px 8px 12px;
  }
  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-width: 85ch;
  }
  ul li {
    display: flex;
    gap: 12px;
    padding: 2px 0;
  }
  .path {
    overflow-wrap: anywhere;
  }
  @media (max-width: 900px) {
    ol > li {
      grid-template-columns: 1fr;
      gap: 4px;
    }
  }
</style>
