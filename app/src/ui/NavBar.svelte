<script lang="ts">
  import { drag } from "../lib/drag.svelte";
  import { COMPUTER } from "../lib/format";
  import { keys } from "../lib/keys";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const tab = $derived(store.tab);
  const saved = $derived(tab ? store.servers.get(tab.server) : undefined);
  const crumbs = $derived.by(() => {
    if (!tab) return [];
    const parts = tab.path.split("/").filter(Boolean);
    return [
      { name: saved?.server.name ?? "/", path: "/" },
      ...parts.map((name, i) => ({ name, path: "/" + parts.slice(0, i + 1).join("/") })),
    ];
  });
  // Keep the last folder visible in a long path.
  let path: HTMLDivElement;
  $effect(() => {
    void crumbs;
    path.scrollLeft = path.scrollWidth;
  });
</script>

<div class="bar">
  <button class="h tool" onclick={() => tab && store.step(tab, -1)} disabled={!store.online || !tab?.at} aria-label="Back" title={keys("Back (Alt+Left)")}><Icon name="back" /></button>
  <button class="h tool" onclick={() => tab && store.step(tab, 1)} disabled={!store.online || !tab || tab.at >= tab.history.length - 1} aria-label="Forward" title={keys("Forward (Alt+Right)")}><Icon name="forward" /></button>
  <button class="h tool" onclick={() => tab && store.load(tab, true)} disabled={!store.online} aria-label="Refresh" title="Refresh (F5)"><Icon name="reload" /></button>
  <div class="path" bind:this={path}>
    {#if tab}
      {#if saved?.group}<span class="group">{saved.group.name}</span>{/if}
      {#each crumbs as crumb, i (crumb.path)}
        {#if i}<Icon name="chevron" size={12} />{/if}
        <button class={["o", { here: i === crumbs.length - 1, target: drag.target?.crumb && drag.target.path === crumb.path }]} data-crumb={crumb.path} onclick={() => store.go(tab, crumb.path)}>{crumb.name}</button>
      {/each}
    {:else}<span class="none">Not connected</span>{/if}
  </div>
  <label class={{ disabled: !tab }}>
    <Icon name="search" size={14} />
    {#if tab}
      <input id="search" aria-label="Search this folder" placeholder="Search this folder" title={keys("Search (Ctrl+F)")} bind:value={tab.query}
        oninput={() => (tab.scrollTop = 0)} onkeydown={(e) => e.key === "Escape" && (tab.query = "")} />
    {:else}<input aria-label="Search this folder" placeholder="Search this folder" disabled />{/if}
  </label>
  <button class={["h panel", { on: store.computerShown && tab }]} onclick={() => store.toggleComputer()} disabled={!tab} aria-pressed={store.computerShown} title={keys("Files on this computer (Ctrl+B)")}><Icon name="computer" />{COMPUTER}</button>
  <button class={["h panel", { on: store.panel && tab }]} onclick={() => (store.panel = !store.panel)} disabled={!tab} aria-pressed={store.panel} title={keys("Bottom panel (Ctrl+J)")}><Icon name="terminal" />Terminal</button>
</div>

<style>
  .bar { display: flex; align-items: center; gap: 4px; height: 50px; flex: none; padding: 0 10px; background: var(--bar); }
  .tool { width: 34px; height: 34px; flex: none; border-radius: 6px; display: grid; place-items: center; }
  .path { flex: 1; min-width: 0; display: flex; align-items: center; gap: 2px; height: 34px; margin-left: 6px; padding: 0 5px; border-radius: 6px; background: var(--tint); overflow: hidden; white-space: nowrap; }
  .group { flex: none; height: 24px; padding: 0 9px; margin-right: 4px; border-radius: 4px; background: var(--fill); color: #fff; font-weight: 600; line-height: 24px; }
  .path button { flex: none; height: 26px; padding: 0 7px; border-radius: 4px; }
  .path .here { font-weight: 600; }
  .path .target { background: var(--fill); }
  .none { padding: 0 7px; color: #c3c5cc; }
  label { display: flex; align-items: center; gap: 8px; width: 240px; flex: 0 1 240px; min-width: 120px; height: 34px; margin-left: 6px; padding: 0 10px; border-radius: 6px; background: var(--field); color: #b3b5bd; }
  label.disabled { opacity: 0.6; }
  input { flex: 1; min-width: 0; height: 100%; border: 0; background: none; color: var(--ink); font: inherit; outline: 0; }
  label:focus-within { box-shadow: inset 0 0 0 1px #8b8d95; }
  input::placeholder { color: #a9abb4; }
  .panel { height: 34px; flex: none; margin-left: 6px; padding: 0 11px; border-radius: 6px; display: flex; align-items: center; gap: 7px; }
  .on { background: var(--hover); }
</style>
