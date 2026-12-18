<script lang="ts">
  import { pickFiles, type Config } from "./api";
  import { words } from "./format";
  let { config = $bindable(), isNew = false }: { config: Config; isNew?: boolean } = $props();
  const platforms = ["linux", "windows", "macos", "android", "ios", "web", "server"];
  const techs = [
    ["rust", "Rust"],
    ["tauri", "Tauri"],
    ["android", "Android"],
    ["python", "Python (uv)"],
    ["node", "Node"],
  ] as const;
  const names: Record<string, string> = {
    linux: "Linux",
    windows: "Windows",
    macos: "macOS",
    android: "Android",
    ios: "iOS",
    web: "Web",
    server: "Server",
  };
  const toggle = (list: string[], x: string) => (list.includes(x) ? list.filter((y) => y !== x) : [...list, x]);
</script>

<div class="stack">
  <div class="form2">
    <label class="field"><span>Name</span><input bind:value={config.name} placeholder="my-project" /></label>
    <label class="field">
      <span>Description</span><input bind:value={config.description} placeholder="One line about the project" />
    </label>
  </div>
  <fieldset>
    <legend>Platforms</legend>
    <div class="row wrap opts">
      {#each platforms as p (p)}<label class="check">
          <input
            type="checkbox"
            checked={config.platforms.includes(p)}
            onchange={() => (config.platforms = toggle(config.platforms, p))}
          />{names[p]}
        </label>{/each}
    </div>
  </fieldset>
  <fieldset>
    <legend>Technologies</legend>
    <div class="row wrap opts">
      {#each techs as [t, l] (t)}<label class="check">
          <input
            type="checkbox"
            checked={config.technologies.includes(t)}
            onchange={() => (config.technologies = toggle(config.technologies, t))}
          />{l}
        </label>{/each}
    </div>
    <p class="muted small-text">
      {isNew
        ? "These decide the build commands. Choose none if you want to discuss it with the agent."
        : "Shown in the overview."}
    </p>
  </fieldset>
  <div class="form2">
    <label class="field">
      <span>Versioning</span>
      <select bind:value={config.versioning.scheme}>
        <option value="date-hash">Date and commit (v20270101-adecb1a)</option><option value="semver">
          Semantic (v1.2.3)
        </option><option value="none">None</option>
      </select>
    </label>
    <label class="field">
      <span>How agents document the history</span>
      <select bind:value={config.history.method}>
        <option value="both">Screenshots and text</option><option value="screenshots">Screenshots</option><option
          value="notes"
        >
          Text
        </option><option value="none">Not at all</option>
      </select>
    </label>
    {#if isNew}<label class="field">
        <span>License</span><select bind:value={config.license}>
          <option value="">None yet</option><option value="MIT">MIT</option>
        </select>
      </label>{/if}
  </div>
  <div class="form2">
    <label class="field">
      <span>Signing of builds</span>
      <select bind:value={config.signing.method}>
        <option value="none">Not signed</option><option value="android">Android keystore</option><option value="gpg">
          GPG
        </option>
      </select>
    </label>
    {#if config.signing.method === "android"}
      <label class="field">
        <span>Keystore file</span><span class="row">
          <input class="mono" bind:value={config.signing.key} placeholder="~/keystores/app.jks" /><button
            onclick={async () => {
              const [f] = await pickFiles("Choose the keystore");
              if (f) config.signing.key = f;
            }}
          >
            Choose
          </button>
        </span>
      </label>
      <label class="field"><span>Key alias</span><input class="mono" bind:value={config.signing.alias} /></label>
    {:else if config.signing.method === "gpg"}
      <label class="field">
        <span>Key id or fingerprint</span><input class="mono" bind:value={config.signing.key} placeholder="0123ABCD…" />
      </label>
    {/if}
  </div>
  {#if config.signing.method !== "none"}<p class="muted small-text">
      Passwords are never stored. You are asked for them in the terminal.
    </p>{/if}
  <div class="row wrap opts">
    <label class="check">
      <input type="checkbox" bind:checked={config.github.enabled} />Use GitHub for the repository and releases (gh)
    </label>
    {#if config.github.enabled}<label class="row">
        New repositories are <select class="auto" bind:value={config.github.visibility}>
          <option value="private">private</option><option value="public">public</option>
        </select>
      </label>{/if}
  </div>
  {#if !isNew}
    <div class="form2">
      <label class="field">
        <span>Folders the clean button may delete</span><input
          class="mono"
          value={config.artifacts.paths.join(", ")}
          onchange={(e) => (config.artifacts.paths = words(e.currentTarget.value))}
          placeholder="Common ones are found automatically"
        />
      </label>
      <label class="field">
        <span>Folders with finished builds</span><input
          class="mono"
          value={config.artifacts.outputs.join(", ")}
          onchange={(e) => (config.artifacts.outputs = words(e.currentTarget.value))}
        />
      </label>
      <label class="field">
        <span>Other screenshot folders to show</span><input
          class="mono"
          value={config.history.extra.join(", ")}
          onchange={(e) => (config.history.extra = words(e.currentTarget.value))}
        />
      </label>
    </div>
  {/if}
</div>

<style>
  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 6px;
  }
  legend {
    font-weight: 550;
    font-size: 13px;
    padding: 0 0 6px;
  }
  .opts {
    gap: 8px 18px;
  }
  .auto {
    width: auto;
  }
</style>
