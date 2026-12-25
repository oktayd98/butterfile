<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Transfers from "./Transfers.svelte";

  const showing = $derived(store.panel && store.view === "terminal");
  // xterm and the shell load when the terminal is first shown in a tab, then live until the tab
  // closes.
  const opened = new SvelteSet<number>();
  $effect(() => {
    if (showing && store.tab) opened.add(store.tab.id);
  });
  const terminal = () => import("./Terminal.svelte");

  let height = $state(206);
  let from: { y: number; height: number } | null = null;
  const resize = (e: PointerEvent) => {
    if (from) height = Math.max(110, Math.min(innerHeight - 300, from.height + from.y - e.clientY));
  };
</script>

<section aria-label="Bottom panel" style:height="{height}px" hidden={!store.panel || !store.tab}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onpointerdown={(e) => { from = { y: e.clientY, height }; e.currentTarget.setPointerCapture(e.pointerId); }}
    onpointermove={resize} onpointerup={() => (from = null)} onpointercancel={() => (from = null)}></div>
  <div class="tabs">
    <button class={{ on: store.view === "terminal" }} onclick={() => (store.view = "terminal")}>Terminal</button>
    <button class={{ on: store.view === "transfers" }} onclick={() => (store.view = "transfers")}>Transfers{store.active ? ` (${store.active})` : ""}</button>
    <button class="h close" onclick={() => (store.panel = false)} aria-label="Close panel"><Icon name="close" size={14} /></button>
  </div>
  <div class="body">
    {#each store.tabs.filter((t) => opened.has(t.id)) as tab (tab.id)}
      {#await terminal() then { default: Terminal }}
        <Terminal {tab} visible={showing && store.tab === tab} />
      {/await}
    {/each}
    {#if store.view === "transfers"}<Transfers />{/if}
  </div>
</section>

<style>
  section { position: relative; flex: none; display: flex; flex-direction: column; border-top: 1px solid var(--line); background: var(--panel); }
  section[hidden] { display: none; }
  .grip { position: absolute; z-index: 1; left: 0; right: 0; top: -3px; height: 6px; cursor: ns-resize; }
  .tabs { display: flex; align-items: center; gap: 18px; height: 36px; flex: none; padding: 0 10px 0 18px; }
  .tabs button:not(.close) { height: 36px; border-bottom: 2px solid transparent; color: var(--mute); }
  .tabs .on:not(.close) { border-color: var(--accent); color: var(--ink); }
  .close { margin-left: auto; width: 28px; height: 28px; border-radius: 5px; display: grid; place-items: center; }
  .body { position: relative; flex: 1; min-height: 0; }
</style>
