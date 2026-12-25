<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { colorOf } from "../lib/colors";
  import { last } from "../lib/format";
  import { MAC } from "../lib/keys";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Warning from "./Warning.svelte";

  const appWindow = getCurrentWindow();
  let maximized = $state(false);
  let fullscreen = $state(false);
  onMount(() => {
    const read = async () => {
      if (MAC) fullscreen = await appWindow.isFullscreen();
      else maximized = await appWindow.isMaximized();
    };
    void read();
    addEventListener("resize", read);
    return () => removeEventListener("resize", read);
  });
</script>

<!-- On macOS the system draws its window buttons over the left end of this row. -->
<header class={{ mac: MAC && !fullscreen }} data-tauri-drag-region>
  <nav aria-label="Tabs">
    {#each store.tabs as tab (tab.id)}
      {const active = $derived(tab === store.tab)}
      {const color = $derived(colorOf(store.servers.get(tab.server)?.group?.color ?? "gray"))}
      {const state = $derived(store.links[tab.server]?.state)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class={["tab", { active }]} style:--fill={color.fill} style:--accent={color.line}
        onauxclick={(e) => e.button === 1 && store.closeTab(tab)}>
        <button class="pick" onclick={() => (store.tab = tab)} title="{store.name(tab.server)}: {tab.path}">
          {#if state === "off" || state === "retrying"}<Warning size={14} />{:else}<span class="mark"></span>{/if}
          <strong>{store.name(tab.server)}</strong><span class="folder">{last(tab.path)}</span>
        </button>
        <button class="o close" onclick={() => store.closeTab(tab)} aria-label="Close tab"><Icon name="close" size={14} /></button>
      </div>
    {/each}
    <button class="h add" onclick={() => (store.dialog = { server: null })} aria-label="Add server" title="Add server"><Icon name="plus" /></button>
  </nav>
  {#if !MAC}<div class="window">
    <button class="h" onclick={() => appWindow.minimize()} aria-label="Minimize"><Icon name="minimize" size={14} /></button>
    <button class="h" onclick={() => appWindow.toggleMaximize()} aria-label={maximized ? "Restore" : "Maximize"}>
      <Icon name={maximized ? "restore" : "maximize"} size={14} />
    </button>
    <button class="quit" onclick={() => appWindow.close()} aria-label="Close"><Icon name="close" size={16} /></button>
  </div>{/if}
</header>

<style>
  header { display: flex; align-items: flex-end; height: 42px; flex: none; padding-left: 8px; background: var(--deep); border-bottom: 2px solid var(--fill); }
  .mac { padding-left: 84px; }
  nav { display: flex; gap: 4px; min-width: 0; }
  .tab { display: flex; align-items: center; height: 34px; width: 188px; min-width: 60px; flex: 0 1 188px; border-radius: 8px 8px 0 0; color: var(--text); }
  .tab:hover { background: var(--bar); }
  .tab.active { background: var(--fill); color: #fff; }
  .pick { flex: 1; min-width: 0; height: 100%; display: flex; align-items: center; gap: 9px; padding-left: 12px; white-space: nowrap; overflow: hidden; }
  strong { font-weight: 600; }
  .folder { overflow: hidden; text-overflow: ellipsis; }
  .mark { width: 9px; height: 9px; flex: none; border-radius: 2px; background: var(--accent); }
  .active .mark { background: #fff; }
  .close { width: 26px; height: 26px; margin-right: 5px; border-radius: 5px; display: grid; place-items: center; }
  .add { width: 34px; height: 30px; flex: none; border-radius: 6px; display: grid; place-items: center; }
  .window { margin-left: auto; align-self: stretch; display: flex; color: var(--text); }
  .window button { width: 46px; display: grid; place-items: center; }
  .quit:hover { background: #c42b1c; color: #fff; }
</style>
