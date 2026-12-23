<script lang="ts">
  import type { Group, Server } from "../lib/api";
  import { colorOf } from "../lib/colors";
  import { drag } from "../lib/drag.svelte";
  import { mod, secondary } from "../lib/keys";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Menu from "./Menu.svelte";

  let menu = $state.raw<{ server?: Server; group?: Group; x: number; y: number } | null>(null);
  let deleting = $state(false);

  function openMenu(event: MouseEvent, of: { server?: Server; group?: Group }) {
    event.preventDefault();
    deleting = false;
    menu = { ...of, x: event.clientX, y: event.clientY };
  }
  /** The menu is gone by the time the action runs, so the action gets what it was opened for. */
  function run(action: (of: { server?: Server; group?: Group }) => void) {
    const of = menu!;
    menu = null;
    action(of);
  }
  const labels = { on: "Connected", connecting: "Connecting", retrying: "Reconnecting", off: "Connection lost" };

  // --- Dragging a server to another group ---
  let press: { server: Server; group: string; x: number; y: number } | null = null;
  /** The group the dragged server comes from; "" is no group. */
  let from = $state<string | null>(null);
  let target = $state<string | null>(null);
  /** The click that ends a drag must not open the server. */
  let dragged = false;

  function down(event: PointerEvent, server: Server, group: string) {
    dragged = false;
    if (event.button === 0 && !secondary(event)) press = { server, group, x: event.clientX, y: event.clientY };
  }
  function moved(event: PointerEvent) {
    if (!press) return;
    const { clientX: x, clientY: y } = event;
    if (from === null) {
      if (Math.hypot(x - press.x, y - press.y) < 5) return;
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
      dragged = true;
      from = press.group;
    }
    drag.ghost = { text: press.server.name, x: x + 12, y: y + 8 };
    const over = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-group]")?.dataset.group;
    target = over === undefined || over === from ? null : over;
  }
  function released() {
    if (press && target !== null) void store.moveServer(press.server.id, target || null);
    end();
  }
  function end() {
    if (from !== null) drag.ghost = null;
    press = from = target = null;
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && end()} />

{#snippet entry(server: Server, group: string, tint: string)}
  {const state = $derived(store.links[server.id]?.state)}
  {const tabs = $derived(store.tabs.filter((t) => t.server === server.id).length)}
  <button class={["h server", { known: state, current: store.tab?.server === server.id }]} style:--tint={tint}
    title="{server.user}@{server.host}" onclick={(e) => !dragged && (mod(e) ? store.newTab(server.id) : store.openServer(server.id))}
    oncontextmenu={(e) => openMenu(e, { server })}
    onpointerdown={(e) => down(e, server, group)} onpointermove={moved} onpointerup={released} onpointercancel={end}>
    <span class="name">{server.name}</span>
    {#if tabs > 1}<small>{tabs} tabs</small>{/if}
    <span class="dot {state ?? ''}" title={state ? labels[state] : "Not connected"}></span>
  </button>
{/snippet}

<aside aria-label="Saved servers">
  {#if store.ready && !store.servers.size && !store.groups.length}<p>No saved servers yet.</p>{/if}
  {#each store.groups as group (group.id)}
    {const color = $derived(colorOf(group.color))}
    <div class={["group", { target: target === group.id }]} data-group={group.id} style:--tint={color.tint} style:--accent={color.line}>
      <button class="h title" onclick={() => store.toggleGroup(group)} oncontextmenu={(e) => openMenu(e, { group })} aria-expanded={group.open}>
        <span class={["turn", { open: group.open }]}><Icon name="chevron" size={12} /></span>
        <span class="mark" style:background={color.line}></span>
        <span class="name">{group.name}</span><span class="count">{group.servers.length}</span>
      </button>
      {#if group.open}
        {#each group.servers as server (server.id)}{@render entry(server, group.id, color.tint)}
        {:else}<div class="none">Empty. Drag a server here.</div>{/each}
      {/if}
    </div>
  {/each}
  {#if store.ungrouped.length || from}
    <div class={["group", { target: target === "", plain: !store.groups.length }]} data-group="" style:--tint={colorOf("gray").tint} style:--accent={colorOf("gray").line}>
      {#if store.groups.length}<div class="title"><span class="name">Ungrouped</span><span class="count">{store.ungrouped.length}</span></div>{/if}
      {#each store.ungrouped as server (server.id)}{@render entry(server, "", colorOf("gray").tint)}
      {:else}<div class="none">Drop here to ungroup.</div>{/each}
    </div>
  {/if}
  <button class="h title add" onclick={() => (store.dialog = { server: null })} disabled={!!store.broken}><Icon name="plus" size={12} />Add server</button>
</aside>

{#if menu}
  {const { server, group } = $derived(menu)}
  <Menu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    {#if deleting}
      <button role="menuitem" class="h danger" onclick={() => run((of) => (of.server ? store.removeServer(of.server) : store.removeGroup(of.group!)))}>
        Delete "{(server ?? group)?.name}"{group?.servers.length ? ", keep its servers" : ""}
      </button>
      <button role="menuitem" class="h" onclick={() => (menu = null)}>Cancel</button>
    {:else if server}
      <button role="menuitem" class="h" onclick={() => run((of) => store.newTab(of.server!.id))}>Open in a new tab</button>
      <button role="menuitem" class="h" onclick={() => run((of) => (store.dialog = { server: of.server! }))}>Edit</button>
      <button role="menuitem" class="h danger" onclick={() => (deleting = true)}>Delete…</button>
    {:else}
      <button role="menuitem" class="h danger" onclick={() => (deleting = true)}>Delete group…</button>
    {/if}
  </Menu>
{/if}

<style>
  aside { width: 224px; flex: none; padding: 10px 8px; overflow-y: auto; border-right: 1px solid var(--line); }
  p { margin: 4px 8px 10px; color: #b3b5bd; }
  .group { margin-bottom: 8px; border-radius: 6px; }
  .group.target { background: var(--tint); box-shadow: inset 0 0 0 1px var(--accent); }
  .group > div.title { padding-left: 28px; }
  .plain .server { padding-left: 12px; }
  .none { height: 30px; padding: 0 9px 0 41px; color: #a9abb4; font-size: 12px; line-height: 30px; white-space: nowrap; }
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
</style>
