<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { DIR } from "../lib/api";
  import { drag } from "../lib/drag.svelte";
  import { date, last, permissions, size } from "../lib/format";
  import { MAC, keys, mod, secondary } from "../lib/keys";
  import { store, type Pane, type Tab } from "../lib/state.svelte";
  import type { SortKey } from "../lib/view";
  import Menu from "./Menu.svelte";

  let { pane }: { pane: Pane } = $props();

  // A list stays on its side: only the tab behind the server list changes.
  const local = untrack(() => pane.local);
  const s3 = $derived(!local && store.isS3((pane as Tab).server));
  const prefix = local ? "local" : "row";
  const ROW = 30;
  // WebView2 scrolls on a separate thread and can be a frame or two ahead of JavaScript. This
  // margin prevents blank rows at the edge even at 30,000 pixels per second.
  const OVERSCAN = 18;
  type Column = [SortKey, string];
  const COLUMNS: Column[] = local
    ? [["name", "Name"], ["size", "Size"]]
    : [["name", "Name"], ["modified", "Modified"], ["size", "Size"], ["owner", "Owner"], ["mode", "Permissions"]];

  let section: HTMLElement;
  let list: HTMLDivElement;
  let pool: Row[] = [];
  let cursor = $state(0);
  let anchor = 0;
  /** `area`: moving selects an area instead of dragging files. `kept` stays selected while doing so. */
  let press: { x: number; y: number; area: boolean; kept: ReadonlySet<number> } | null = null;
  let menu = $state<{ x: number; y: number; to: string; onRow: boolean } | null>(null);

  // Rows are drawn by hand, not by Svelte: the number of elements is fixed, and scrolling changes
  // only the text of rows that come into view.
  class Row {
    element = document.createElement("div");
    cells = new Map<SortKey, Text>();
    icon = document.createElement("i");
    hint = document.createElement("b");
    index = -1;

    constructor() {
      this.element.setAttribute("role", "option");
      for (const [column] of COLUMNS) {
        const cell = document.createTextNode("");
        const span = document.createElement("span");
        span.className = column;
        if (column === "name") span.append(this.icon);
        span.append(cell);
        this.element.append(span);
        this.cells.set(column, cell);
      }
      this.element.append(this.hint);
      list.append(this.element);
    }

    /** Where the part that drags the file ends on screen: after the name, or a little later if it is short. */
    gripEnd() {
      const name = this.icon.parentElement!;
      const range = document.createRange();
      range.selectNodeContents(name);
      const { left, right } = name.getBoundingClientRect();
      return Math.max(left + 80, Math.min(range.getBoundingClientRect().right, right) + 4);
    }

    set(column: SortKey, text: () => string) {
      const cell = this.cells.get(column);
      if (cell) cell.data = text();
    }

    paint(index: number) {
      this.index = index;
      const { data, rows } = pane;
      this.element.hidden = index >= rows.length;
      if (this.element.hidden) return;
      const i = rows[index];
      const kind = data.kinds[i];
      this.element.id = `${prefix}-${index}`;
      this.element.style.transform = `translateY(${index * ROW}px)`;
      this.icon.className = kind === DIR ? "dir" : kind === 2 ? "link" : "file";
      this.set("name", () => data.names[i]);
      this.set("modified", () => date(data.modified[i]));
      this.set("size", () => (kind === DIR ? "" : size(data.sizes[i])));
      this.set("owner", () => data.owners[data.owner_ids[i]]);
      this.set("mode", () => permissions(data.modes[i]));
      this.mark();
    }

    mark() {
      if (this.element.hidden || this.index < 0) return;
      const selected = pane.selected.has(pane.rows[this.index]);
      const over = drag.target?.pane === pane && drag.target.row === this.index;
      this.element.className =
        "row" + (selected ? " selected" : "") + (over ? " target" : "") + (selected && drag.source === pane ? " moving" : "");
      this.element.setAttribute("aria-selected", String(selected));
      this.hint.textContent = over ? drag.hint : "";
    }
  }

  function render() {
    if (!pool.length) return;
    const first = Math.max(0, Math.floor(list.scrollTop / ROW) - OVERSCAN);
    for (let i = first; i < first + pool.length; i++) {
      const row = pool[i % pool.length];
      if (row.index !== i) row.paint(i);
    }
  }
  function repaint() {
    for (const row of pool) row.index = -1;
    render();
  }
  const markAll = () => pool.forEach((row) => row.mark());

  onMount(() => {
    const sizes = new ResizeObserver(() => {
      const wanted = Math.ceil(list.clientHeight / ROW) + 2 * OVERSCAN;
      while (pool.length < wanted) pool.push(new Row());
      while (pool.length > wanted) pool.pop()!.element.remove();
      repaint();
    });
    sizes.observe(list);
    const remove = drag.add({ get pane() { return pane; }, element: section, rowAt });
    return () => {
      sizes.disconnect();
      remove();
    };
  });

  let shown: { pane?: Pane; data?: unknown; rows?: unknown } = {};
  $effect(() => {
    const { data, rows } = pane;
    if (shown.pane !== pane || shown.rows !== rows) {
      endArea();
      const fresh = shown.pane !== pane || (shown.data !== data && pane.scrollTop === 0);
      shown = { pane, data, rows };
      if (fresh) cursor = anchor = 0;
      cursor = Math.min(cursor, Math.max(0, rows.length - 1));
      // Svelte has already updated the height before this effect runs.
      list.scrollTop = pane.scrollTop;
      repaint();
      untrack(reveal);
    }
  });
  $effect(() => {
    void [pane.selected, drag.source, drag.target, drag.incoming];
    markAll();
  });

  let queued = false;
  function scrolled() {
    pane.scrollTop = list.scrollTop;
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      render();
      if (area) sweep();
    });
  }

  // --- Selection ---
  function rowAt(x: number, y: number): number {
    const box = list.getBoundingClientRect();
    if (x < box.left || x >= box.left + list.clientWidth || y < box.top || y >= box.bottom) return -1;
    const row = Math.floor((y - box.top + list.scrollTop) / ROW);
    return row < pane.rows.length ? row : -1;
  }

  function range(from: number, to: number) {
    const selected = new Set<number>();
    for (let r = Math.min(from, to); r <= Math.max(from, to); r++) selected.add(pane.rows[r]);
    pane.selected = selected;
  }

  function select(row: number, extend = false, toggle = false) {
    cursor = row;
    if (extend) return range(anchor, row);
    anchor = row;
    if (toggle) {
      const next = new Set(pane.selected);
      const i = pane.rows[row];
      if (!next.delete(i)) next.add(i);
      pane.selected = next;
    } else pane.selected = new Set([pane.rows[row]]);
  }

  function scrollTo(row: number) {
    const top = row * ROW;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (top + ROW > list.scrollTop + list.clientHeight) list.scrollTop = top + ROW - list.clientHeight;
  }

  function reveal() {
    if (pane.reveal === null) return;
    const row = pane.rows.findIndex((i) => pane.data.names[i] === pane.reveal);
    if (row < 0) return;
    pane.reveal = null;
    select(row);
    scrollTo(row);
  }

  function enter(row: number) {
    const i = pane.rows[row];
    if (i === undefined) return;
    if (!pane.local) void store.enter(pane as Tab, i);
    else if (pane.data.kinds[i] === DIR || pane.data.kinds[i] === 2) pane.go(pane.child(i));
  }

  function key(event: KeyboardEvent) {
    const page = Math.max(1, Math.floor(list.clientHeight / ROW) - 1);
    const end = pane.rows.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: cursor + 1, ArrowUp: cursor - 1, PageDown: cursor + page, PageUp: cursor - page, Home: 0, End: end,
    };
    if (event.altKey) return;
    // As in Finder: Command with an arrow opens or goes up, and with Backspace it deletes.
    if (MAC && event.metaKey && ["ArrowUp", "ArrowDown", "Backspace"].includes(event.key)) {
      event.preventDefault();
      if (event.key === "ArrowUp") pane.up();
      else if (event.key === "ArrowDown") enter(cursor);
      else if (!local) store.askRemove(pane as Tab);
      return;
    }
    if (event.key in moves && end >= 0) {
      const row = Math.max(0, Math.min(end, pane.selected.size ? moves[event.key] : cursor));
      select(row, event.shiftKey);
      scrollTo(row);
    } else if (event.key === "Enter") enter(cursor);
    else if (event.key === "Backspace") pane.up();
    else if (event.key === "F2" && !local) store.askRename(pane as Tab);
    else if (event.key === "Delete" && !local) store.askRemove(pane as Tab);
    else if (event.key === "Escape") {
      const kept = area ? press!.kept : new Set<number>();
      endArea();
      pane.selected = kept;
    }
    else if (event.key.toLowerCase() === "a" && mod(event)) pane.selected = new Set(pane.rows);
    else if (event.key.toLowerCase() === "c" && event.shiftKey && mod(event) && !local) void store.copyPath(pane as Tab);
    else return;
    event.preventDefault();
  }

  // --- Selecting an area ---
  /** Start of the area in list coordinates, and the rows it covers now. */
  let area: { x: number; y: number; first: number; last: number } | null = null;
  let frame = $state.raw<{ left: number; top: number; width: number; height: number } | null>(null);
  let pointer = { x: 0, y: 0 };
  let scrolling = 0;

  /** As in Explorer: the icon and the name drag the file, the rest of an unselected row does not. */
  function grabs(row: number, x: number) {
    if (row < 0 || !pane.path) return false;
    return pane.selected.has(pane.rows[row]) || x <= pool[row % pool.length].gripEnd();
  }

  function sweep() {
    if (!area || !press) return;
    const box = list.getBoundingClientRect();
    const height = Math.max(pane.rows.length * ROW, list.clientHeight);
    const x = Math.max(0, Math.min(list.clientWidth, pointer.x - box.left));
    const inside = Math.max(box.top, Math.min(box.bottom, pointer.y));
    const y = Math.max(0, Math.min(height, inside - box.top + list.scrollTop));
    const top = Math.min(area.y, y);
    const bottom = Math.max(area.y, y);
    frame = { left: Math.min(area.x, x), top, width: Math.abs(area.x - x), height: bottom - top };

    const first = Math.floor(top / ROW);
    const last = Math.min(pane.rows.length - 1, Math.floor(bottom / ROW));
    if (first !== area.first || last !== area.last) {
      area.first = first;
      area.last = last;
      const selected = new Set(press.kept);
      for (let r = first; r <= last; r++) selected.add(pane.rows[r]);
      pane.selected = selected;
      if (first <= last) [anchor, cursor] = y < area.y ? [last, first] : [first, last];
    }
    // Beyond the edge the list scrolls, faster the farther away the pointer is.
    if (pointer.y !== inside && !scrolling) scrolling = requestAnimationFrame(pull);
  }

  function pull() {
    scrolling = 0;
    if (!area) return;
    const box = list.getBoundingClientRect();
    const beyond = pointer.y < box.top ? pointer.y - box.top : Math.max(0, pointer.y - box.bottom);
    if (!beyond) return;
    list.scrollTop += Math.sign(beyond) * Math.min(60, 2 + Math.abs(beyond) / 4);
    sweep();
  }

  function endArea() {
    if (!area) return;
    area = null;
    frame = null;
    press = null;
  }

  // --- Dragging ---
  function down(event: PointerEvent) {
    const { clientX: x, clientY: y } = event;
    // The scroll bar belongs to the browser.
    if (event.button !== 0 || secondary(event) || x >= list.getBoundingClientRect().left + list.clientWidth) return;
    const row = rowAt(x, y);
    const adds = mod(event) || event.shiftKey;
    press = { x, y, area: !grabs(row, x), kept: adds ? pane.selected : new Set() };
    if (row < 0) {
      if (!adds) pane.selected = new Set();
    } else if (adds || !pane.selected.has(pane.rows[row])) {
      // Pressing a selected row keeps the selection, so that several items can be dragged.
      select(row, event.shiftKey, mod(event));
    }
    list.setPointerCapture(event.pointerId);
  }

  function endPress() {
    endArea();
    press = null;
    drag.end();
  }

  function moved(event: PointerEvent) {
    if (!press) return;
    const { clientX: x, clientY: y } = event;
    if (press.area) {
      pointer = { x, y };
      if (!area) {
        if (Math.hypot(x - press.x, y - press.y) < 5) return;
        const box = list.getBoundingClientRect();
        area = { x: press.x - box.left, y: press.y - box.top + list.scrollTop, first: -1, last: -1 };
      }
      return sweep();
    }
    if (!drag.source) {
      // The top of the computer holds shortcuts, not files.
      if (!store.online || !pane.selected.size || !pane.path || Math.hypot(x - press.x, y - press.y) < 5) return;
      drag.start(pane);
    }
    // Leaving the window ends the in-app drag and starts the operating system's drag.
    if (!local && (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight)) {
      press = null;
      list.releasePointerCapture(event.pointerId);
      void drag.leave(pane as Tab);
      return;
    }
    drag.over(x, y);
  }

  function released(event: PointerEvent) {
    if (!press) return;
    if (area) return endArea();
    press = null;
    if (drag.source) return drag.drop();
    const row = rowAt(event.clientX, event.clientY);
    if (row >= 0 && !mod(event) && !event.shiftKey) select(row);
  }

  // --- Menu ---
  async function openMenu(event: MouseEvent) {
    const row = rowAt(event.clientX, event.clientY);
    if (!pane.path || (row < 0 && local)) return;
    if (row < 0) pane.selected = new Set();
    else if (!pane.selected.has(pane.rows[row])) select(row);
    const { clientX: x, clientY: y } = event;
    const folder = local ? store.tab?.path : await store.downloadFolder().catch(() => null);
    menu = { x, y, to: folder ? (local ? last(folder) : store.computer.title(folder)) : "", onRow: row >= 0 };
  }
  function run(ask: (tab: Tab) => void) {
    menu = null;
    ask(pane as Tab);
  }
  function transfer() {
    menu = null;
    if (!local) void store.download(pane as Tab, pane.selectedNames());
    else if (store.tab) void store.upload(store.tab, pane.selectedItems().map(pane.child), store.tab.path);
  }

  function sortBy(column: SortKey) {
    pane.descending = pane.sort === column && !pane.descending;
    pane.sort = column;
    pane.scrollTop = 0;
  }
</script>

<section
  class={{ off: !local && !store.online, over: drag.target?.pane === pane && drag.target.row < 0 && !drag.target.crumb, local, s3 }}
  aria-label={local ? "Files on this computer" : "Files on the server"} bind:this={section}
>
  <div class="head">
    {#each COLUMNS as [column, label] (column)}
      <button class={column} onclick={() => sortBy(column)}>
        {label}{pane.sort === column ? (pane.descending ? " ↓" : " ↑") : ""}
      </button>
    {/each}
  </div>
  <div
    class="list" bind:this={list} tabindex="0" role="listbox" aria-label="Files" aria-multiselectable="true"
    aria-activedescendant={pane.rows.length ? `${prefix}-${cursor}` : undefined}
    onscroll={scrolled} onkeydown={key} onpointerdown={down} onpointermove={moved} onpointerup={released}
    onpointercancel={endPress} oncontextmenu={openMenu} ondblclick={(e) => enter(rowAt(e.clientX, e.clientY))}
  >
    <div style:height="{pane.rows.length * ROW}px"></div>
    {#if frame}<div class="area" style:left="{frame.left}px" style:top="{frame.top}px" style:width="{frame.width}px" style:height="{frame.height}px"></div>{/if}
  </div>
  {#if !pane.rows.length && !pane.loading}
    <p class="empty">
      {#if pane.error}The folder could not be opened: {pane.error}.
      {:else if pane.query}Nothing in this folder matches "{pane.query}".
      {:else if local}This folder is empty.
      {:else}This folder is empty. Drag files here to upload them.{/if}
    </p>
  {/if}
</section>
{#if menu}
  <Menu x={menu.x} y={menu.y} onclose={() => (menu = null)}>
    {#if menu.onRow}
      <button role="menuitem" class="h" disabled={!store.online || !menu.to} onclick={transfer}>
        {local ? "Upload" : "Download"}<span>{menu.to}</span>
      </button>
    {/if}
    {#if !local}
      {#if menu.onRow}
        <button role="menuitem" class="h" disabled={!store.online || pane.selected.size !== 1 || (s3 && pane.data.kinds[pane.selectedItems()[0]] === DIR)} onclick={() => run((t) => store.askRename(t))}>Rename<span>F2</span></button>
        {#if !s3}<button role="menuitem" class="h" disabled={!store.online} onclick={() => run((t) => store.askPermissions(t))}>Permissions…</button>{/if}
      {/if}
      <button role="menuitem" class="h" onclick={() => run((t) => void store.copyPath(t))}>{pane.selected.size > 1 ? "Copy paths" : "Copy path"}<span>{keys("Ctrl+Shift+C")}</span></button>
      {#if menu.onRow}
        <button role="menuitem" class="h danger" disabled={!store.online} onclick={() => run((t) => store.askRemove(t))}>Delete…<span>Delete</span></button>
      {/if}
      <hr />
      <button role="menuitem" class="h" disabled={!store.online || !!pane.error} onclick={() => run((t) => store.askNew(t, true))}>New folder<span>{keys("Ctrl+Shift+N")}</span></button>
      <button role="menuitem" class="h" disabled={!store.online || !!pane.error} onclick={() => run((t) => store.askNew(t, false))}>New file</button>
    {/if}
  </Menu>
{/if}

<style>
  section { position: relative; flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; container-type: inline-size; }
  .off { opacity: 0.65; }
  .head, .list :global(.row) {
    display: grid; grid-template-columns: minmax(140px, 1fr) 124px 72px minmax(90px, 170px) 84px; gap: 14px;
    padding: 0 12px;
  }
  .local .head, .local .list :global(.row) { grid-template-columns: minmax(0, 1fr) 72px; }
  /* Files on S3 have no owner and no permissions. */
  .s3 .head .owner, .s3 .head .mode, .s3 .list :global(.row .owner), .s3 .list :global(.row .mode) { display: none; }
  /* A narrow list drops the least needed columns, so that names stay readable. */
  @container (max-width: 640px) {
    section:not(.local) > .head, section:not(.local) > .list :global(.row) { grid-template-columns: minmax(140px, 1fr) 124px 72px 84px; }
    .head .owner, .list :global(.row .owner) { display: none; }
  }
  section.s3 > .head, section.s3 > .list :global(.row) { grid-template-columns: minmax(140px, 1fr) 124px 72px; }
  @container (max-width: 480px) {
    section:not(.local) > .head, section:not(.local) > .list :global(.row) { grid-template-columns: minmax(100px, 1fr) 72px; }
    .head .modified, .head .mode, .list :global(.row .modified), .list :global(.row .mode) { display: none; }
  }
  .head { flex: none; height: 32px; margin: 0 12px 0 6px; border-bottom: 1px solid var(--line); color: var(--mute); }
  .head button { text-align: left; white-space: nowrap; overflow: hidden; }
  .head button:hover { color: var(--ink); }
  .head .size { text-align: right; }
  .list { position: relative; flex: 1; min-height: 0; overflow: hidden scroll; outline: none; contain: strict; }
  .over .list { box-shadow: inset 0 0 0 2px var(--accent); }
  .list::-webkit-scrollbar { width: 12px; }
  .list::-webkit-scrollbar-thumb { background: var(--raised); border: 3px solid var(--bg); border-radius: 6px; min-height: 40px; }
  .list :global(.row) {
    position: absolute; left: 6px; right: 0; top: 0; height: 30px; line-height: 30px; contain: strict;
    border-radius: 5px; color: var(--soft);
  }
  .list :global(.row[hidden]) { display: none; }
  .list :global(.row > span) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list :global(.row > .name) { color: var(--ink); }
  .list :global(.row > .size) { text-align: right; }
  .list :global(.row:hover) { background: var(--shade); }
  .list :global(.row.selected) { background: var(--selected); }
  .list:focus-visible :global(.row.selected) { box-shadow: inset 2px 0 0 var(--ink); }
  .list :global(.row.moving) { opacity: 0.45; }
  .list :global(.row.target) { background: var(--tint); }
  .list :global(.row b) {
    position: absolute; right: 12px; top: 0; padding: 0 8px; font-weight: 600; color: var(--accent);
    background: var(--tint);
  }
  .list :global(.row b:empty) { display: none; }
  .list :global(i) {
    display: inline-block; width: 16px; height: 16px; margin-right: 9px; vertical-align: -3px;
    background: var(--file);
  }
  .list :global(i.dir) { background-image: url("/folder.svg"); }
  .list :global(i.link) { background-image: var(--link); }
  .area { position: absolute; z-index: 1; border: 1px solid var(--mute); background: var(--shade-2); pointer-events: none; }
  .empty {
    position: absolute; inset: 80px 24px auto; margin: 0; text-align: center; color: var(--mute); pointer-events: none;
    overflow-wrap: anywhere;
  }
</style>
