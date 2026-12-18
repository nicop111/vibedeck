<script module lang="ts">
  import { call } from "./api";

  const base64 = (b: Blob) =>
    new Promise<string>((ok, bad) => {
      const r = new FileReader();
      r.onload = () => ok((r.result as string).split(",")[1] ?? "");
      r.onerror = () => bad(r.error);
      r.readAsDataURL(b);
    });

  export const attachBlob = async (project: string, name: string, b: Blob) =>
    call<string>("attach_data", { project, name, data: await base64(b) });

  /** Files from a paste event, e.g. a copied screenshot. */
  export function pasted(e: ClipboardEvent): File[] {
    return [...(e.clipboardData?.items ?? [])]
      .filter((i) => i.kind === "file")
      .map((i) => i.getAsFile()!)
      .filter(Boolean);
  }
</script>

<script lang="ts">
  import { on, pickFiles } from "./api";
  import Icon from "./Icon.svelte";
  import Sketch from "./Sketch.svelte";
  import { app } from "./state.svelte";

  let {
    project,
    onfiles,
    small = false,
    active = true,
  }: { project: string; onfiles: (paths: string[]) => void; small?: boolean; active?: boolean } = $props();
  let drawing = $state(false);

  async function add(files: string[]) {
    if (!files.length) return;
    const r = await app.try(call<string[]>("attach_files", { project, files }));
    if (r) onfiles(r);
  }

  // Files dropped anywhere on the window go to the active attachment control.
  $effect(() => {
    if (!active || !project) return;
    let off = () => {};
    let gone = false;
    void on<{ paths: string[] }>("tauri://drag-drop", (e) => void add(e.paths)).then((f) => (gone ? f() : (off = f)));
    return () => {
      gone = true;
      off();
    };
  });
</script>

<button class:small disabled={!project} onclick={async () => add(await pickFiles("Attach files"))}>
  <Icon name="clip" />Attach
</button>
<button class:small disabled={!project} onclick={() => (drawing = true)}><Icon name="pen" />Sketch</button>

{#if drawing}
  <Sketch
    onclose={() => (drawing = false)}
    onsave={async (b) => {
      const p = await app.try(attachBlob(project, "sketch.png", b));
      if (p) {
        onfiles([p]);
        drawing = false;
      }
    }}
  />
{/if}
