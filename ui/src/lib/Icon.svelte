<script module lang="ts">
  // Simple line icons on a 24 px grid.
  const paths = {
    grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
    agent: "M5 8h14v11H5zM12 8V4M9 13v1M15 13v1M2 13v2M22 13v2",
    disk: "M4 6c0-4 16-4 16 0s-16 4-16 0v12c0 4 16 4 16 0V6M4 12c0 4 16 4 16 0",
    settings: "M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4",
    plus: "M12 5v14M5 12h14",
    import: "M12 4v11M7 10l5 5 5-5M4 19h16",
    folder: "M3 6h6l2 2h10v11H3z",
    globe: "M12 3a9 9 0 100 18 9 9 0 000-18zM3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18",
    code: "M8 7l-5 5 5 5M16 7l5 5-5 5M14 4l-4 16",
    terminal: "M4 5h16v14H4zM7 9l3 3-3 3M12 15h4",
    play: "M7 4l13 8-13 8z",
    stop: "M6 6h12v12H6z",
    x: "M6 6l12 12M18 6L6 18",
    check: "M4 12l5 5L20 6",
    chevron: "M9 6l6 6-6 6",
    down: "M6 9l6 6 6-6",
    max: "M4 14v6h6M20 10V4h-6M4 20l7-7M20 4l-7 7",
    trash: "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
    edit: "M4 20l1-5L16 4l4 4L9 19z",
    repeat: "M17 3l3 3-3 3M20 6H8a4 4 0 00-4 4v1M7 21l-3-3 3-3M4 18h12a4 4 0 004-4v-1",
    star: "M12 3l2.8 5.8 6.2.9-4.5 4.4 1 6.3-5.5-3-5.500 3 1-6.300L3 9.700l6.200-.9z",
    clip: "M20 11l-8.500 8.500a5 5 0 01-7-7L13 4a3.300 3.300 0 014.700 4.700L9.500 17a1.700 1.700 0 01-2.400-2.400L14 7.500",
    pen: "M4 20c4 0 3-4 6-4M10 16L19 4l2 2-9 12z",
    image: "M3 5h18v14H3zM3 16l5-5 5 5 3-3 5 5M16 9h.01",
    flag: "M5 21V4M5 4h13l-3 4.500 3 4.500H5",
    note: "M5 3h10l4 4v14H5zM9 10h6M9 14h6",
    shield: "M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6z",
    hammer: "M14 4l6 6-3 3-6-6zM12.500 8.500L4 17l3 3 8.500-8.500",
    link: "M10 14a4 4 0 006 0l3-3a4 4 0 00-6-6l-1 1M14 10a4 4 0 00-6 0l-3 3a4 4 0 006 6l1-1",
    undo: "M9 7L4 12l5 5M4 12h11a5 5 0 010 10h-1",
    arrow: "M5 19L19 5M10 5h9v9",
    square: "M4 5h16v14H4z",
    circle: "M12 4a8 8 0 100 16 8 8 0 000-16z",
    text: "M5 6V4h14v2M12 4v16M9 20h6",
    warn: "M12 4l10 17H2zM12 10v5M12 18h.01",
  };
  export type IconName = keyof typeof paths;
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={paths[name]} />
</svg>

<style>
  svg {
    flex: none;
  }
</style>
