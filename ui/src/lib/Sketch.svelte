<script lang="ts">
  import { pasted } from "./Attach.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  let { onsave, onclose }: { onsave: (b: Blob) => void; onclose: () => void } = $props();

  type Tool = "pen" | "arrow" | "square" | "circle" | "text";
  type Shape = { tool: Tool; color: string; size: number; points: [number, number][]; text?: string };
  const W = 1280,
    H = 800;
  const tools: [Tool, IconName, string][] = [
    ["pen", "pen", "Pen"],
    ["arrow", "arrow", "Arrow"],
    ["square", "square", "Box"],
    ["circle", "circle", "Ellipse"],
    ["text", "text", "Text"],
  ];
  const colors = ["#191919", "#dc3c3d", "#257de0", "#008a17", "#f2a600"];
  let tool = $state<Tool>("pen");
  let color = $state(colors[0]!);
  let size = $state(4);
  let shapes = $state.raw<Shape[]>([]);
  let draft = $state.raw<Shape | null>(null);
  let image = $state.raw<ImageBitmap | null>(null);
  let typing = $state<{ x: number; y: number; text: string } | null>(null);
  let canvas: HTMLCanvasElement;

  function draw(c: CanvasRenderingContext2D, s: Shape) {
    const [a, b] = [s.points[0]!, s.points.at(-1)!];
    Object.assign(c, {
      strokeStyle: s.color,
      fillStyle: s.color,
      lineWidth: s.size,
      lineCap: "round",
      lineJoin: "round",
    });
    c.beginPath();
    if (s.tool === "pen") {
      c.moveTo(...a);
      for (const p of s.points) c.lineTo(...p);
    } else if (s.tool === "square") {
      c.rect(a[0], a[1], b[0] - a[0], b[1] - a[1]);
    } else if (s.tool === "circle") {
      c.ellipse((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, Math.abs(b[0] - a[0]) / 2, Math.abs(b[1] - a[1]) / 2, 0, 0, 7);
    } else if (s.tool === "arrow") {
      const w = Math.atan2(b[1] - a[1], b[0] - a[0]),
        l = 10 + s.size * 3;
      c.moveTo(...a);
      c.lineTo(...b);
      for (const d of [-0.5, 0.5]) {
        c.moveTo(...b);
        c.lineTo(b[0] - l * Math.cos(w + d), b[1] - l * Math.sin(w + d));
      }
    } else {
      c.font = `${14 + s.size * 3}px "Inter Variable", sans-serif`;
      c.textBaseline = "top";
      c.fillText(s.text ?? "", ...a);
      return;
    }
    c.stroke();
  }

  $effect(() => {
    const c = canvas.getContext("2d")!;
    c.fillStyle = "#ffffff";
    c.fillRect(0, 0, W, H);
    if (image) {
      const f = Math.min(W / image.width, H / image.height, 1);
      c.drawImage(image, (W - image.width * f) / 2, (H - image.height * f) / 2, image.width * f, image.height * f);
    }
    for (const s of draft ? [...shapes, draft] : shapes) draw(c, s);
  });

  const at = (e: PointerEvent): [number, number] => {
    const r = canvas.getBoundingClientRect();
    return [((e.clientX - r.left) * W) / r.width, ((e.clientY - r.top) * H) / r.height];
  };
  function commitText() {
    if (typing?.text.trim())
      shapes = [...shapes, { tool: "text", color, size, points: [[typing.x, typing.y]], text: typing.text }];
    typing = null;
  }
  function down(e: PointerEvent) {
    if (e.button) return;
    if (typing) return commitText();
    const p = at(e);
    if (tool === "text") {
      e.preventDefault();
      typing = { x: p[0], y: p[1], text: "" };
      return;
    }
    canvas.setPointerCapture(e.pointerId);
    draft = { tool, color, size, points: [p, p] };
  }
  function move(e: PointerEvent) {
    if (!draft) return;
    const p = at(e);
    draft = { ...draft, points: draft.tool === "pen" ? [...draft.points, p] : [draft.points[0]!, p] };
  }
  function up() {
    if (draft) shapes = [...shapes, draft];
    draft = null;
  }
  async function background(files: File[]) {
    const f = files.find((f) => f.type.startsWith("image/"));
    if (f) image = await createImageBitmap(f);
  }
  function key(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === "z" && !typing) {
      e.preventDefault();
      shapes = shapes.slice(0, -1);
    }
  }
  function save() {
    commitText();
    // After the effect has drawn the last text.
    requestAnimationFrame(() => canvas.toBlob((b) => b && onsave(b), "image/png"));
  }
  const focus = (n: HTMLElement) => n.focus();
</script>

<svelte:window onkeydown={key} onpaste={(e) => void background(pasted(e))} />

<Modal title="Sketch" width={1040} {onclose}>
  <div class="row wrap bar">
    {#each tools as [t, icon, label] (t)}
      <button class="small" class:on={tool === t} aria-pressed={tool === t} onclick={() => (tool = t)}>
        <Icon name={icon} />{label}
      </button>
    {/each}
    <span class="row">
      {#each colors as c (c)}
        <button
          class="swatch"
          class:on={color === c}
          style:background={c}
          aria-label="Colour {c}"
          aria-pressed={color === c}
          onclick={() => (color = c)}
        ></button>
      {/each}
    </span>
    <label class="row small-text">Size <input type="range" min="2" max="16" bind:value={size} /></label>
    <span class="grow"></span>
    <label class="file">
      <Icon name="image" />Image to draw on<input
        type="file"
        accept="image/*"
        onchange={(e) => void background([...(e.currentTarget.files ?? [])])}
      />
    </label>
    <button class="small" disabled={!shapes.length} onclick={() => (shapes = shapes.slice(0, -1))}>
      <Icon name="undo" />Undo
    </button>
  </div>
  <div class="paper">
    <canvas
      bind:this={canvas}
      width={W}
      height={H}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={up}
    ></canvas>
    {#if typing}
      <input
        class="typing"
        use:focus
        bind:value={typing.text}
        style:left="{(typing.x / W) * 100}%"
        style:top="{(typing.y / H) * 100}%"
        style:color
        placeholder="Type, then Enter"
        onkeydown={(e) => {
          if (e.key === "Enter") commitText();
          if (e.key === "Escape") {
            e.stopPropagation();
            e.preventDefault();
            typing = null;
          }
        }}
      />
    {/if}
  </div>
  <p class="muted small-text">You can also paste a screenshot and draw on it.</p>
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" disabled={!shapes.length && !image && !typing} onclick={save}>Attach sketch</button>
  {/snippet}
</Modal>

<style>
  .bar {
    margin-bottom: 10px;
  }
  .on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .swatch {
    width: 24px;
    min-height: 24px;
    padding: 0;
    border-radius: 50%;
  }
  .paper {
    position: relative;
    border: 1px solid var(--line);
    border-radius: 8px;
    overflow: hidden;
    margin-bottom: 8px;
  }
  canvas {
    display: block;
    width: 100%;
    cursor: crosshair;
    touch-action: none;
  }
  .paper .typing {
    position: absolute;
    width: 260px;
    background: #ffffffe0;
  }
  .file {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    cursor: pointer;
    padding: 3px 9px;
    border: 1px solid var(--line-strong);
    border-radius: var(--r);
  }
  .file input {
    position: absolute;
    width: 1px;
    min-height: 1px;
    height: 1px;
    opacity: 0;
    padding: 0;
  }
  .file:focus-within {
    outline: 2px solid var(--accent);
  }
</style>
