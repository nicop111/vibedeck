<script lang="ts">
  // Coverage over time: one line, always on a scale from 0 to 100 %.
  import type { Point } from "./api";
  import { dateTime } from "./format";
  let { points }: { points: Point[] } = $props();
  let width = $state(600);
  let at = $state<number | null>(null);
  const H = 130,
    L = 40,
    R = 14,
    T = 10,
    B = 8;
  const pct = (p: Point) => (p.total ? (p.covered / p.total) * 100 : 0);
  const x = (i: number) => L + (i / Math.max(1, points.length - 1)) * (width - L - R);
  const y = (v: number) => T + (1 - v / 100) * (H - T - B);
  const path = $derived(points.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(pct(p)).toFixed(1)}`).join(""));
  const shown = $derived(at === null ? null : points[at]!);
  function move(e: PointerEvent) {
    const left = (e.currentTarget as Element).getBoundingClientRect().left;
    at = Math.max(
      0,
      Math.min(points.length - 1, Math.round(((e.clientX - left - L) / (width - L - R)) * (points.length - 1))),
    );
  }
</script>

<div class="trend" bind:clientWidth={width}>
  <svg
    {width}
    height={H}
    role="img"
    aria-label="Coverage from {pct(points[0]!).toFixed(1)} to {pct(points.at(-1)!).toFixed(
      1,
    )} percent over {points.length} measurements"
    onpointermove={move}
    onpointerleave={() => (at = null)}
  >
    {#each [0, 50, 100] as v (v)}<line x1={L} x2={width - R} y1={y(v)} y2={y(v)} class="grid" /><text
        x={L - 8}
        y={y(v) + 4}
      >
        {v}%
      </text>{/each}
    <path d={path} />
    {#if at !== null}<line class="cross" x1={x(at)} x2={x(at)} y1={T} y2={H - B} />{/if}
    <circle cx={x(at ?? points.length - 1)} cy={y(pct(points[at ?? points.length - 1]!))} r="4.5" />
  </svg>
  {#if shown && at !== null}<div class="label" style:left="{Math.min(width - 190, Math.max(0, x(at) - 85))}px">
      <strong>{pct(shown).toFixed(1)}%</strong>
      {shown.commit}<br /><span>{dateTime(shown.time)}</span>
    </div>{/if}
</div>

<style>
  .trend {
    position: relative;
  }
  svg {
    display: block;
  }
  .grid {
    stroke: var(--line);
  }
  .cross {
    stroke: var(--line-strong);
  }
  text {
    fill: var(--ink-2);
    font-size: 11.5px;
    text-anchor: end;
  }
  path {
    fill: none;
    stroke: var(--c-source);
    stroke-width: 2;
    stroke-linejoin: round;
  }
  circle {
    fill: var(--c-source);
    stroke: var(--surface);
    stroke-width: 2;
  }
  .label {
    position: absolute;
    top: -34px;
    padding: 5px 9px;
    border-radius: 6px;
    background: var(--ink);
    color: var(--page);
    font-size: 12.5px;
    pointer-events: none;
    white-space: nowrap;
  }
</style>
