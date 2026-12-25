<script lang="ts">
  import { COMPUTER } from "../lib/format";
  import { COMPUTER_WIDTH, store } from "../lib/state.svelte";
  import FileList from "./FileList.svelte";
  import Icon from "./Icon.svelte";

  const pane = store.computer;

  /** Space kept for the server list. The styles below use the same limits when the window shrinks. */
  const REST = 240;
  const MIN = 200;
  let element: HTMLDivElement;
  let from: { x: number; width: number } | null = null;

  function resize(width: number) {
    store.computerWidth = Math.round(Math.max(MIN, Math.min(element.parentElement!.clientWidth - REST, width)));
  }
  function keep() {
    from = null;
    localStorage.setItem("computerWidth", String(store.computerWidth));
  }
  function key(event: KeyboardEvent) {
    const by = { ArrowLeft: -20, ArrowRight: 20 }[event.key];
    if (!by) return;
    event.preventDefault();
    resize(element.offsetWidth + by);
    keep();
  }
</script>

<div class="pane" bind:this={element} style:width="{store.computerWidth}px">
  <div class="where">
    <button class="h up" onclick={pane.up} disabled={!pane.path} aria-label="Parent folder" title="Parent folder"><Icon name="up" size={14} /></button>
    <button class="h" onclick={() => pane.go("")}>{COMPUTER}</button>
    {#if pane.path}<Icon name="chevron" size={12} /><span title={pane.path}>{pane.title(pane.path)}</span>{/if}
  </div>
  <FileList {pane} />
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="grip" role="separator" aria-orientation="vertical" aria-label="Width of the computer panel" aria-valuenow={store.computerWidth}
    tabindex="0" title="Drag to resize, double-click to reset" onkeydown={key}
    onpointerdown={(e) => { if (e.button) return; from = { x: e.clientX, width: element.offsetWidth }; e.currentTarget.setPointerCapture(e.pointerId); }}
    onpointermove={(e) => from && resize(from.width + e.clientX - from.x)} onpointerup={keep} onpointercancel={keep}
    ondblclick={() => { resize(COMPUTER_WIDTH); keep(); }}></div>
</div>

<style>
  .pane { position: relative; min-width: 200px; max-width: calc(100% - 240px); flex: none; display: flex; flex-direction: column; border-right: 1px solid var(--line); }
  .where { display: flex; align-items: center; gap: 2px; height: 34px; flex: none; padding: 0 12px 0 8px; white-space: nowrap; }
  .where button { height: 26px; padding: 0 7px; border-radius: 4px; }
  .where .up { width: 26px; padding: 0; display: grid; place-items: center; }
  .where span { padding: 0 7px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; }
  .grip { position: absolute; z-index: 2; top: 0; bottom: 0; right: -5px; width: 9px; cursor: col-resize; outline: 0; touch-action: none; }
  .grip::after { content: ""; position: absolute; inset: 0 3px; }
  .grip:hover::after, .grip:active::after, .grip:focus-visible::after { background: var(--edge); }
</style>
