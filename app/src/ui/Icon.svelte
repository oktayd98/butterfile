<script lang="ts">
  const paths = {
    close: "M4 4l8 8M12 4l-8 8", plus: "M8 3v10M3 8h10", back: "M14 8H2.5M7 3.5L2.5 8 7 12.5",
    forward: "M2 8h11.5M9 3.5L13.5 8 9 12.5", reload: "M13.5 8a5.5 5.5 0 1 1-1.7-4M13.5 1.8v2.7h-2.7",
    search: "M10.6 6.4a4.2 4.2 0 1 1-8.4 0 4.2 4.2 0 0 1 8.4 0M9.6 9.6L13.5 13.5", chevron: "M6 3.5L10.5 8 6 12.5",
    transfers: "M5 13.5v-11M2 5.5l3-3 3 3M11 2.5v11M8 10.5l3 3 3-3",
    terminal: "M3 2.5h10A1.5 1.5 0 0 1 14.5 4v8a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12V4A1.5 1.5 0 0 1 3 2.5M4.5 6l2 2-2 2M8.5 10h3",
    up: "M8 13.5V3M3.5 7.5L8 3l4.5 4.5", computer: "M3 2.5h10a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H3A1.5 1.5 0 0 1 1.5 12V4A1.5 1.5 0 0 1 3 2.5M8 2.5v11",
    settings: "M2 4.5h7M13 4.5h1M2 11.5h1M7 11.5h7M13 4.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0M7 11.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
    more: "M2.9 8a.5.5 0 1 0 1 0a.5.5 0 1 0-1 0M7.5 8a.5.5 0 1 0 1 0a.5.5 0 1 0-1 0M12.1 8a.5.5 0 1 0 1 0a.5.5 0 1 0-1 0", folder: "M1.5 4a1 1 0 0 1 1-1h3.4l1.5 1.7h6.1a1 1 0 0 1 1 1V12a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1z",
    minimize: "M3 8.5h10", maximize: "M3.5 3.5h9v9h-9z", restore: "M3.5 5.5h7v7h-7zM5.5 5.5v-2h7v7h-2",
  };
  let { name, size = 16 }: { name: keyof typeof paths; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>
