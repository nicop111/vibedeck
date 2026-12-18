<script lang="ts">
  import { call, type Finding, type Report } from "../lib/api";
  import { plural } from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import { app } from "../lib/state.svelte";
  let { project }: { project: string } = $props();
  let report = $state<Report | null>(null);
  let busy = $state(false);
  const groups = [
    [
      "secret",
      "Secrets",
      "Revoke the key first: anyone who has a copy of the repository has it too. Then remove it from the code.",
    ],
    [
      "email",
      "Email addresses",
      "Visible to everyone who can read the repository. Use your noreply address for new commits.",
    ],
    ["path", "Home directory paths", "They show your user name. Use relative paths, $HOME or ~ instead."],
  ] as const;
  const places: Record<string, string> = { message: "Commit message", author: "Author field", tag: "Tag" };
  async function scan() {
    busy = true;
    report = (await app.try(call<Report>("secrets_scan", { project }))) ?? null;
    busy = false;
  }
  async function allow(f: Finding) {
    if (
      !(await app.confirm({
        title: "Mark as harmless?",
        body: `${f.value}\n\nIt will not be reported again. The decision is saved in the repository.`,
        action: "Mark as harmless",
      }))
    )
      return;
    if ((await app.try(call("secrets_allow", { project, fingerprint: f.fingerprint }))) !== undefined)
      report!.findings = report!.findings.filter((x) => x !== f);
  }
  const hook = $derived(app.current?.checks.find((c) => c.name === "Secret scan hook")?.ok);
</script>

<div class="panel pad row">
  <span class={hook ? "good" : "warn"}><Icon name={hook ? "shield" : "warn"} size={20} /></span>
  <div class="grow">
    {hook
      ? "New commits are checked for secrets, email addresses and personal paths."
      : "New commits are not checked yet."}
  </div>
  {#if !hook}<button onclick={() => (app.tab = "setup")}>Set up the hook</button>{/if}
  <button class="primary" disabled={busy} onclick={scan}>{busy ? "Scanning…" : "Scan entire history"}</button>
</div>
<p class="muted small-text">
  The scan covers every commit on every branch and tag: file contents, commit messages and author fields. Nothing leaves
  this computer.
</p>

{#if report}
  {#if !report.findings.length}
    <div class="panel empty">
      <span class="good"><Icon name="check" size={28} /></span>
      <h2>Nothing found</h2>
      <p>{plural(report.commits, "commit")} checked in {report.seconds.toFixed(1)} seconds.</p>
    </div>
  {:else}
    <div class="panel pad row">
      <div class="grow">
        <strong>{plural(report.findings.length, "finding")}</strong> in {plural(report.commits, "commit")}.
        <div class="muted small-text">
          An agent can remove them from the whole history. It is given masked values only, and asks before it pushes.
          Mark false positives as harmless first.
        </div>
      </div>
      <button onclick={() => app.fixSecrets(project, report!.findings)}><Icon name="agent" />Fix with an agent</button>
    </div>
    {#each groups as [kind, title, hint] (kind)}
      {@const list = report.findings.filter((f) => f.kind === kind)}
      {#if list.length}
        <section class="stack tight">
          <div>
            <h2 class="row">
              <span class={kind === "secret" ? "bad" : "warn"}><Icon name="warn" /></span>{title} ({list.length})
            </h2>
            <p class="muted small-text">{hint}</p>
          </div>
          <div class="panel">
            <table>
              <thead><tr><th>Found</th><th>Where</th><th>Commit</th><th></th></tr></thead><tbody>
                {#each list as f, i (i)}
                  <tr>
                    <td class="found">
                      <div class="mono ellipsis">{f.value}</div>
                      <div class="muted small-text">{f.rule}{f.count > 1 ? `, ${f.count} times` : ""}</div>
                    </td>
                    <td class="where">
                      <div class="ellipsis" class:mono={!!f.file} title={f.file}>
                        {f.file ? `${f.file}:${f.line}` : places[f.place]}
                      </div>
                    </td>
                    <td>
                      <code>{f.commit}</code>
                      <div class="muted small-text">{f.date}</div>
                    </td><td class="num"><button class="small" onclick={() => allow(f)}>Harmless</button></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </section>
      {/if}
    {/each}
    <details class="panel pad">
      <summary>How to remove something from the history</summary>
      <div class="stack tight steps">
        <p>
          Removing it in a new commit is not enough, because old commits keep it. Rewriting history changes all later
          commit hashes, and every copy of the repository has to be cloned again.
        </p>
        <p>
          <strong>Fix with an agent</strong> does this with <code>vibedeck rewrite</code>. It saves a backup, changes
          only what contains a finding, and updates every reference to a commit. You can also run it yourself: the ids
          are in the output of <code>vibedeck scan</code>.
        </p>
        <p>
          Afterwards, force-push and ask the hosting service to delete cached copies. The backup still contains the
          values, so delete it when everything works.
        </p>
      </div>
    </details>
  {/if}
{/if}

<style>
  .found {
    max-width: 0;
    width: 38%;
  }
  .where {
    max-width: 0;
    width: 38%;
  }
  summary {
    cursor: pointer;
    font-weight: 550;
  }
  .steps {
    margin-top: 10px;
    max-width: 80ch;
  }
</style>
