<script lang="ts">
  import type { Snippet } from "svelte";

  let { x, y, onclose, children }: { x: number; y: number; onclose: () => void; children: Snippet } = $props();
  let width = $state(0);
  let height = $state(0);
</script>

<svelte:window onpointerdown={(e) => !(e.target as Element).closest(".menu") && onclose()} onkeydown={(e) => e.key === "Escape" && onclose()} onblur={onclose} />

<!-- The focus stays where it was, so that a dialog opened from here can give it back. -->
<div class="menu" role="menu" tabindex="-1" onmousedown={(e) => e.preventDefault()} bind:offsetWidth={width} bind:offsetHeight={height}
  style:left="{Math.min(x, innerWidth - width - 4)}px" style:top="{Math.max(4, Math.min(y, innerHeight - height - 4))}px">
  {@render children()}
</div>

<style>
  .menu { position: fixed; z-index: 10; min-width: 170px; max-width: 360px; max-height: calc(100vh - 8px); overflow-y: auto; padding: 4px; border-radius: 8px; background: var(--bar); border: 1px solid var(--frame); box-shadow: 0 8px 24px var(--shadow); }
  .menu :global(button) { display: flex; align-items: center; gap: 24px; width: 100%; height: 30px; padding: 0 10px; border-radius: 5px; text-align: left; white-space: nowrap; }
  .menu :global(hr) { margin: 4px 6px; border: 0; border-top: 1px solid var(--frame); }
  .menu :global(.label) { padding: 5px 10px; font-size: 12px; color: var(--mute); }
  .menu :global(.mark) { width: 9px; height: 9px; margin: 0; flex: none; border-radius: 2px; }
  .menu :global(.mark + b) { margin-left: -14px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; }
  .menu :global(.danger) { color: var(--danger); }
  .menu :global(button:disabled span) { color: inherit; }
  .menu :global(button span) { margin-left: auto; color: var(--mute); overflow: hidden; text-overflow: ellipsis; }
</style>
