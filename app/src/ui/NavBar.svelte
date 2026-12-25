<script lang="ts">
  import { tick, untrack } from "svelte";
  import { drag } from "../lib/drag.svelte";
  import { COMPUTER } from "../lib/format";
  import { keys } from "../lib/keys";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const tab = $derived(store.tab);
  const saved = $derived(tab ? store.servers.get(tab.server) : undefined);
  const s3 = $derived(store.isS3(tab?.server));
  const crumbs = $derived.by(() => {
    if (!tab) return [];
    const parts = tab.path.split("/").filter(Boolean);
    return [
      { name: saved?.server.name ?? "/", path: "/" },
      ...parts.map((name, i) => ({ name, path: "/" + parts.slice(0, i + 1).join("/") })),
    ];
  });
  // Keep the last folder visible in a long path.
  let path = $state<HTMLDivElement>();
  $effect(() => {
    void crumbs;
    if (path) path.scrollLeft = path.scrollWidth;
  });

  // --- Typing a path ---
  let typed = $state("");
  let finding = $state(false);
  $effect(() => {
    // Another tab or a lost connection ends it.
    void [tab, store.online];
    return () => (store.typing = false);
  });

  function edit(input: HTMLInputElement) {
    typed = untrack(() => tab?.path ?? "");
    finding = false;
    void tick().then(() => {
      input.focus();
      input.select();
    });
  }
  /** Back to the folder names; the keyboard goes to the file list. */
  function done() {
    store.typing = false;
    document.querySelector<HTMLElement>("section[aria-label='Files on the server'] .list")?.focus({ preventScroll: true });
  }
  async function visit(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key === "Escape") return done();
    if (event.key !== "Enter" || event.isComposing || finding || !tab) return;
    const input = event.currentTarget;
    if (!typed.trim()) return done();
    finding = true;
    const found = await store.visit(tab, typed);
    finding = false;
    // The user may have left the field in the meantime.
    if (!input.isConnected) return;
    if (found) done();
    else input.select();
  }
</script>

<div class="bar">
  <button class="h tool" onclick={() => tab && store.step(tab, -1)} disabled={!store.online || !tab?.at} aria-label="Back" title={keys("Back (Alt+Left)")}><Icon name="back" /></button>
  <button class="h tool" onclick={() => tab && store.step(tab, 1)} disabled={!store.online || !tab || tab.at >= tab.history.length - 1} aria-label="Forward" title={keys("Forward (Alt+Right)")}><Icon name="forward" /></button>
  <button class="h tool" onclick={() => tab && store.load(tab, true)} disabled={!store.online} aria-label="Refresh" title="Refresh (F5)"><Icon name="reload" /></button>
  {#if tab && store.typing}
    <!-- Looking something up in another window must not throw away what was typed. -->
    <input class="path type" aria-label="Path of the folder" spellcheck="false" autocomplete="off" bind:value={typed} readonly={finding} {@attach edit}
      onkeydown={visit} onblur={() => document.hasFocus() && (store.typing = false)} />
  {:else}
  <div class="path" bind:this={path}>
    {#if tab}
      {#if saved?.group}<span class="group">{saved.group.name}</span>{/if}
      {#each crumbs as crumb, i (crumb.path)}
        {#if i}<Icon name="chevron" size={12} />{/if}
        <button class={["o", { here: i === crumbs.length - 1, target: drag.target?.crumb && drag.target.path === crumb.path }]} data-crumb={crumb.path} onclick={() => store.go(tab, crumb.path)}>{crumb.name}</button>
      {/each}
      <button class="rest" onclick={() => (store.typing = true)} disabled={!store.online} aria-label="Type a path" title={keys("Type a path (Ctrl+L)")}></button>
    {:else}<span class="none">Not connected</span>{/if}
  </div>
  {/if}
  <label class={{ disabled: !tab }}>
    <Icon name="search" size={14} />
    {#if tab}
      <input id="search" aria-label="Search this folder" placeholder="Search this folder" title={keys("Search (Ctrl+F)")} bind:value={tab.query}
        oninput={() => (tab.scrollTop = 0)} onkeydown={(e) => e.key === "Escape" && (tab.query = "")} />
    {:else}<input aria-label="Search this folder" placeholder="Search this folder" disabled />{/if}
  </label>
  <button class={["h panel", { on: store.computerShown && tab }]} onclick={() => store.toggleComputer()} disabled={!tab} aria-pressed={store.computerShown} title={keys("Files on this computer (Ctrl+B)")}><Icon name="computer" />{COMPUTER}</button>
  <button class={["h panel", { on: store.panel && tab }]} onclick={() => (store.panel = !store.panel)} disabled={!tab} aria-pressed={store.panel} title={keys("Bottom panel (Ctrl+J)")}><Icon name={s3 ? "transfers" : "terminal"} />{s3 ? "Transfers" : "Terminal"}</button>
</div>

<style>
  .bar { display: flex; align-items: center; gap: 4px; height: 50px; flex: none; padding: 0 10px; background: var(--bar); }
  .tool { width: 34px; height: 34px; flex: none; border-radius: 6px; display: grid; place-items: center; }
  .path { flex: 1; min-width: 0; display: flex; align-items: center; gap: 2px; height: 34px; margin-left: 6px; padding: 0 5px; border-radius: 6px; background: var(--tint); overflow: hidden; white-space: nowrap; }
  .group { flex: none; height: 24px; padding: 0 9px; margin-right: 4px; border-radius: 4px; background: var(--fill); color: #fff; font-weight: 600; line-height: 24px; }
  .path button { flex: none; height: 26px; padding: 0 7px; border-radius: 4px; }
  .path .rest { flex: 1 0 28px; align-self: stretch; height: auto; }
  .path .rest:not(:disabled) { cursor: text; }
  .type { height: 34px; padding: 0 12px; user-select: text; }
  .type:focus { outline: 0; box-shadow: inset 0 0 0 1px var(--accent); }
  .path .here { font-weight: 600; }
  .path .target { background: var(--fill); color: #fff; }
  .none { padding: 0 7px; color: var(--text); }
  label { display: flex; align-items: center; gap: 8px; width: 240px; flex: 0 1 240px; min-width: 120px; height: 34px; margin-left: 6px; padding: 0 10px; border-radius: 6px; background: var(--field); color: var(--mute); }
  label.disabled { opacity: 0.6; }
  input { flex: 1; min-width: 0; height: 100%; border: 0; background: none; color: var(--ink); font: inherit; outline: 0; }
  label:focus-within { box-shadow: inset 0 0 0 1px var(--edge); }
  input::placeholder { color: var(--mute); }
  .panel { height: 34px; flex: none; margin-left: 6px; padding: 0 11px; border-radius: 6px; display: flex; align-items: center; gap: 7px; }
  .on { background: var(--hover); }
</style>
