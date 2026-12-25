<script lang="ts">
  import type { Group, Server } from "../lib/api";
  import { colorOf } from "../lib/colors";
  import { drag } from "../lib/drag.svelte";
  import { mod, secondary } from "../lib/keys";
  import { store } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Menu from "./Menu.svelte";

  let menu = $state.raw<{ server?: Server; group?: Group; x: number; y: number } | null>(null);
  let page = $state<"main" | "delete" | "move">("main");

  function openMenu(event: MouseEvent, of: { server?: Server; group?: Group }) {
    event.preventDefault();
    page = "main";
    menu = { ...of, x: event.clientX, y: event.clientY };
  }
  /** The menu of the "more" button opens below the button, also when it was pressed with the keyboard. */
  function openBelow(event: MouseEvent & { currentTarget: HTMLElement }, of: { server?: Server; group?: Group }) {
    const { left, bottom } = event.currentTarget.getBoundingClientRect();
    page = "main";
    menu = { ...of, x: left, y: bottom + 2 };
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
  <div class="row">
    <button class={["h server", { known: state, current: store.tab?.server === server.id }]} style:--tint={tint}
      title={server.login.kind === "s3" ? [server.host || "Amazon S3", server.login.bucket].filter(Boolean).join(", ") : `${server.user}@${server.host}`} onclick={(e) => !dragged && (mod(e) ? store.newTab(server.id) : store.openServer(server.id))}
      oncontextmenu={(e) => openMenu(e, { server })}
      onpointerdown={(e) => down(e, server, group)} onpointermove={moved} onpointerup={released} onpointercancel={end}>
      <span class="name">{server.name}</span>
      {#if tabs > 1}<small>{tabs} tabs</small>{/if}
      <span class="dot {state ?? ''}" title={state ? labels[state] : "Not connected"}></span>
    </button>
    <div class="tools"><button class="o" aria-label="Options for {server.name}" title="Options" onclick={(e) => openBelow(e, { server })}><Icon name="more" /></button></div>
  </div>
{/snippet}

<aside aria-label="Saved servers">
  <div class="saved">
  {#if store.ready && !store.servers.size && !store.groups.length}<p>No saved servers yet.</p>{/if}
  {#each store.groups as group (group.id)}
    {const color = $derived(colorOf(group.color))}
    <div class={["group", { target: target === group.id }]} data-group={group.id} style:--tint={color.tint} style:--accent={color.line}>
      <div class="row">
        <button class="h title" onclick={() => store.toggleGroup(group)} oncontextmenu={(e) => openMenu(e, { group })} aria-expanded={group.open}>
          <span class={["turn", { open: group.open }]}><Icon name="chevron" size={12} /></span>
          <span class="mark" style:background={color.line}></span>
          <span class="name">{group.name}</span><span class="count">{group.servers.length}</span>
        </button>
        <div class="tools">
          <button class="o" aria-label="Add a server to {group.name}" title="Add a server to this group" onclick={() => (store.dialog = { server: null, group: group.id })}><Icon name="plus" size={14} /></button>
          <button class="o" aria-label="Options for {group.name}" title="Options" onclick={(e) => openBelow(e, { group })}><Icon name="more" /></button>
        </div>
      </div>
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
  </div>
  <div class="foot">
    <button class="h add" onclick={() => (store.dialog = { server: null })} disabled={!!store.broken}><Icon name="plus" size={14} />Add server</button>
    <button class="h add" onclick={() => (store.grouping = { group: null })} disabled={!!store.broken}><Icon name="folder" size={14} />New group</button>
  </div>
</aside>

{#if menu}
  {const { server, group } = $derived(menu)}
  <Menu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    {#if page === "delete"}
      <button role="menuitem" class="h danger" onclick={() => run((of) => (of.server ? store.removeServer(of.server) : store.removeGroup(of.group!)))}>
        Delete "{(server ?? group)?.name}"{group?.servers.length ? ", keep its servers" : ""}
      </button>
      <button role="menuitem" class="h" onclick={() => (menu = null)}>Cancel</button>
    {:else if page === "move"}
      {const now = $derived(store.servers.get(server!.id)?.group?.id)}
      <div class="label">Move "{server!.name}" to</div>
      {#each store.groups as g (g.id)}
        <button role="menuitem" class="h" disabled={g.id === now} onclick={() => run((of) => store.moveServer(of.server!.id, g.id))}><i class="mark" style:background={colorOf(g.color).line}></i><b>{g.name}</b></button>
      {/each}
      {#if now}<button role="menuitem" class="h" onclick={() => run((of) => store.moveServer(of.server!.id, null))}>No group</button>{/if}
      {#if store.groups.length}<hr />{/if}
      <button role="menuitem" class="h" onclick={() => run((of) => (store.grouping = { group: null, server: of.server!.id }))}>New group…</button>
    {:else if server}
      <button role="menuitem" class="h" onclick={() => run((of) => store.newTab(of.server!.id))}>Open in a new tab</button>
      <button role="menuitem" class="h" onclick={() => run((of) => (store.dialog = { server: of.server! }))}>Edit…</button>
      <button role="menuitem" class="h" onclick={() => (page = "move")}>Move to group…</button>
      <hr />
      <button role="menuitem" class="h danger" onclick={() => (page = "delete")}>Delete…</button>
    {:else if group}
      {const at = $derived(store.groups.findIndex((g) => g.id === group.id))}
      <button role="menuitem" class="h" onclick={() => run((of) => (store.grouping = { group: of.group! }))}>Edit name, color and servers…</button>
      <button role="menuitem" class="h" onclick={() => run((of) => (store.dialog = { server: null, group: of.group!.id }))}>Add a server…</button>
      <hr />
      <button role="menuitem" class="h" disabled={at <= 0} onclick={() => run((of) => store.moveGroup(of.group!, false))}>Move up</button>
      <button role="menuitem" class="h" disabled={at === store.groups.length - 1} onclick={() => run((of) => store.moveGroup(of.group!, true))}>Move down</button>
      <hr />
      <button role="menuitem" class="h danger" onclick={() => (page = "delete")}>Delete group…</button>
    {/if}
  </Menu>
{/if}

<style>
  aside { width: 224px; flex: none; display: flex; flex-direction: column; border-right: 1px solid var(--line); }
  .saved { flex: 1; min-height: 0; padding: 10px 8px; overflow: hidden auto; }
  .foot { flex: none; display: flex; gap: 2px; padding: 6px 8px; border-top: 1px solid var(--line); }
  .row { position: relative; }
  /* The buttons of a row appear when it is pointed at or reached with the keyboard. */
  .tools { position: absolute; right: 26px; top: 3px; display: flex; opacity: 0; pointer-events: none; }
  .row:has(.title) .tools { right: 4px; }
  .tools button { width: 24px; height: 24px; display: grid; place-items: center; border-radius: 5px; }
  .row:hover .tools, .row:focus-within:has(:focus-visible) .tools { opacity: 1; pointer-events: auto; }
  .row:hover .count, .row:hover small, .row:has(:focus-visible) .count, .row:has(:focus-visible) small { visibility: hidden; }
  .row:hover .server .name, .row:has(:focus-visible) .server .name { padding-right: 18px; }
  .row:hover .title .name, .row:has(:focus-visible) .title .name { padding-right: 32px; }
  .row:hover > button { background: var(--hover); }
  .row:hover > .server.current { background: var(--tint); }
  p { margin: 4px 8px 10px; color: var(--mute); }
  .group { margin-bottom: 8px; border-radius: 6px; }
  .group.target { background: var(--tint); box-shadow: inset 0 0 0 1px var(--accent); }
  .group > div.title { padding-left: 28px; }
  .plain .server { padding-left: 12px; }
  .none { height: 30px; padding: 0 9px 0 41px; color: var(--mute); font-size: 12px; line-height: 30px; white-space: nowrap; }
  .title, .server { width: 100%; height: 30px; border-radius: 5px; display: flex; align-items: center; gap: 8px; padding: 0 8px; }
  .title { font-weight: 600; }
  .add { flex: 1; display: flex; align-items: center; justify-content: center; gap: 7px; height: 32px; border-radius: 5px; color: var(--text); white-space: nowrap; }
  .turn { display: grid; }
  .turn.open { transform: rotate(90deg); }
  .mark { width: 9px; height: 9px; flex: none; border-radius: 2px; }
  .name { flex: 1; min-width: 0; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count { font-weight: 400; color: var(--mute); }
  .server { padding: 0 9px 0 41px; color: var(--mute); }
  .server.known { color: var(--text); }
  .server.current { background: var(--tint); color: var(--ink); }
  small { font-size: 12px; color: var(--text); }
  .dot { width: 8px; height: 8px; flex: none; border-radius: 50%; border: 1px solid var(--dim); }
  .dot.on { background: var(--good); border-color: var(--good); }
  .dot.connecting { border-color: var(--good); }
  .dot.off, .dot.retrying { border-color: var(--warn); }
</style>
