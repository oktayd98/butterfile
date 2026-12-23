<script lang="ts">
  import type { Server } from "../lib/api";
  import { colorOf } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let menu = $state<{ server: Server; x: number; y: number } | null>(null);
  let deleting = $state(false);

  function openMenu(event: MouseEvent, server: Server) {
    event.preventDefault();
    deleting = false;
    menu = { server, x: event.clientX, y: Math.min(event.clientY, innerHeight - 130) };
  }
  function run(action: (server: Server) => void) {
    const { server } = menu!;
    menu = null;
    action(server);
  }
  const labels = { on: "Bağlı", connecting: "Bağlanıyor", retrying: "Yeniden bağlanıyor", off: "Bağlantı koptu" };
</script>

<svelte:window onpointerdown={(e) => !(e.target as Element).closest(".menu") && (menu = null)} onkeydown={(e) => e.key === "Escape" && (menu = null)} onblur={() => (menu = null)} />

<aside aria-label="Kayıtlı sunucular">
  {#if store.ready && !store.groups.length}<p>Henüz kayıtlı sunucu yok.</p>{/if}
  {#each store.groups as group (group.id)}
    {const color = $derived(colorOf(group.color))}
    <div class="group">
      <button class="h title" onclick={() => store.toggleGroup(group)} aria-expanded={group.open}>
        <span class={["turn", { open: group.open }]}><Icon name="chevron" size={12} /></span>
        <span class="mark" style:background={color.line}></span>
        <span class="name">{group.name}</span><span class="count">{group.servers.length}</span>
      </button>
      {#if group.open}
        {#each group.servers as server (server.id)}
          {const state = $derived(store.links[server.id]?.state)}
          {const tabs = $derived(store.tabs.filter((t) => t.server === server.id).length)}
          <button class={["h server", { known: state, current: store.tab?.server === server.id }]} style:--tint={color.tint}
            title="{server.user}@{server.host}" onclick={(e) => (e.ctrlKey ? store.newTab(server.id) : store.openServer(server.id))}
            oncontextmenu={(e) => openMenu(e, server)}>
            <span class="name">{server.name}</span>
            {#if tabs > 1}<small>{tabs} sekme</small>{/if}
            <span class="dot {state ?? ''}" title={state ? labels[state] : "Bağlı değil"}></span>
          </button>
        {/each}
      {/if}
    </div>
  {/each}
  <button class="h title add" onclick={() => (store.dialog = { server: null })} disabled={!!store.broken}><Icon name="plus" size={12} />Sunucu ekle</button>
</aside>

{#if menu}
  <div class="menu" role="menu" style:left="{menu.x}px" style:top="{menu.y}px">
    {#if deleting}
      <button role="menuitem" class="h danger" onclick={() => run((s) => store.remove(s))}>"{menu.server.name}" silinsin</button>
      <button role="menuitem" class="h" onclick={() => (menu = null)}>Vazgeç</button>
    {:else}
      <button role="menuitem" class="h" onclick={() => run((s) => store.newTab(s.id))}>Yeni sekmede aç</button>
      <button role="menuitem" class="h" onclick={() => run((s) => (store.dialog = { server: s }))}>Düzenle</button>
      <button role="menuitem" class="h danger" onclick={() => (deleting = true)}>Sil…</button>
    {/if}
  </div>
{/if}

<style>
  aside { width: 224px; flex: none; padding: 10px 8px; overflow-y: auto; border-right: 1px solid var(--line); }
  p { margin: 4px 8px 10px; color: #b3b5bd; }
  .group { margin-bottom: 8px; }
  .title, .server { width: 100%; height: 30px; border-radius: 5px; display: flex; align-items: center; gap: 8px; padding: 0 8px; }
  .title { font-weight: 600; }
  .add { font-weight: 400; color: #d5d6db; }
  .turn { display: grid; }
  .turn.open { transform: rotate(90deg); }
  .mark { width: 9px; height: 9px; flex: none; border-radius: 2px; }
  .name { flex: 1; min-width: 0; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-weight: 400; color: #a9abb4; }
  .server { padding: 0 9px 0 41px; color: #b3b5bd; }
  .server.known { color: #e4e5e9; }
  .server.current { background: var(--tint); color: #fff; }
  small { font-size: 12px; color: #c3c5cc; }
  .dot { width: 8px; height: 8px; flex: none; border-radius: 50%; border: 1px solid var(--dim); }
  .dot.on { background: #5fcf8b; border-color: #5fcf8b; }
  .dot.connecting { border-color: #5fcf8b; }
  .dot.off, .dot.retrying { border-color: #e8c46a; }
  .menu { position: fixed; z-index: 10; min-width: 170px; padding: 4px; border-radius: 8px; background: var(--bar); border: 1px solid #474a53; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); }
  .menu button { display: block; width: 100%; height: 30px; padding: 0 10px; border-radius: 5px; text-align: left; white-space: nowrap; }
  .danger { color: #ffb3a6; }
</style>
