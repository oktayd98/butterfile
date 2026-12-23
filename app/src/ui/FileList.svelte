<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { api, DIR, failure } from "../lib/api";
  import { date, join, parent, permissions, size } from "../lib/format";
  import { store, type Tab } from "../lib/state.svelte";
  import type { SortKey } from "../lib/view";

  let { tab }: { tab: Tab } = $props();

  const ROW = 30;
  // WebView2 scrolls on a separate thread and can be a frame or two ahead of JavaScript. This
  // margin prevents blank rows at the edge even at 30,000 pixels per second.
  const OVERSCAN = 18;
  const COLUMNS: [SortKey, string][] = [
    ["name", "Ad"], ["modified", "Değiştirilme"], ["size", "Boyut"], ["owner", "Sahip"], ["mode", "İzinler"],
  ];

  let list: HTMLDivElement;
  let pool: Row[] = [];
  let cursor = $state(0);
  let anchor = 0;
  let ghost = $state<{ text: string; x: number; y: number } | null>(null);
  /** Where the drop would land: a row index, or with `path` a folder in the address bar. */
  let target: { row: number; path: string } | null = null;
  let incoming = $state(false);
  let press: { x: number; y: number; dragging: boolean } | null = null;

  // Rows are drawn by hand, not by Svelte: the number of elements is fixed, and scrolling changes
  // only the text of rows that come into view.
  class Row {
    element = document.createElement("div");
    cells: Text[] = [];
    icon = document.createElement("i");
    hint = document.createElement("b");
    index = -1;

    constructor() {
      this.element.setAttribute("role", "option");
      for (let i = 0; i < 5; i++) {
        const cell = document.createTextNode("");
        const span = document.createElement("span");
        if (i === 0) span.append(this.icon);
        span.append(cell);
        this.element.append(span);
        this.cells.push(cell);
      }
      this.element.append(this.hint);
      list.append(this.element);
    }

    paint(index: number) {
      this.index = index;
      const { data, rows } = tab;
      this.element.hidden = index >= rows.length;
      if (this.element.hidden) return;
      const i = rows[index];
      const kind = data.kinds[i];
      this.element.id = `row-${index}`;
      this.element.style.transform = `translateY(${index * ROW}px)`;
      this.icon.className = kind === DIR ? "dir" : kind === 2 ? "link" : "file";
      this.cells[0].data = data.names[i];
      this.cells[1].data = date(data.modified[i]);
      this.cells[2].data = kind === DIR ? "" : size(data.sizes[i]);
      this.cells[3].data = data.owners[data.owner_ids[i]];
      this.cells[4].data = permissions(data.modes[i]);
      this.mark();
    }

    mark() {
      if (this.element.hidden || this.index < 0) return;
      const selected = tab.selected.has(tab.rows[this.index]);
      const over = target?.row === this.index;
      this.element.className =
        "row" + (selected ? " selected" : "") + (over ? " target" : "") + (selected && press?.dragging ? " moving" : "");
      this.element.setAttribute("aria-selected", String(selected));
      this.hint.textContent = over ? (incoming ? "Buraya yükle" : "Buraya taşı") : "";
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
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "leave") return endIncoming();
      const x = payload.position.x / devicePixelRatio;
      const y = payload.position.y / devicePixelRatio;
      if (!store.online) return;
      incoming = true;
      aim(x, y);
      if (payload.type !== "drop") return;
      const to = target?.path ?? tab.path;
      endIncoming();
      // A drag that left the app and came back carries no file paths.
      void store.upload(tab, payload.paths, to);
    });
    return () => {
      sizes.disconnect();
      void stop.then((off) => off());
    };
  });

  let shown: { tab?: Tab; data?: unknown; rows?: unknown } = {};
  $effect(() => {
    const { data, rows } = tab;
    if (shown.tab !== tab || shown.rows !== rows) {
      const fresh = shown.tab !== tab || (shown.data !== data && tab.scrollTop === 0);
      shown = { tab, data, rows };
      if (fresh) cursor = anchor = 0;
      cursor = Math.min(cursor, Math.max(0, rows.length - 1));
      // Svelte has already updated the height before this effect runs.
      list.scrollTop = tab.scrollTop;
      repaint();
    }
  });
  $effect(() => {
    void tab.selected;
    markAll();
  });

  let queued = false;
  function scrolled() {
    tab.scrollTop = list.scrollTop;
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      render();
    });
  }

  // --- Selection ---
  function rowAt(x: number, y: number): number {
    const box = list.getBoundingClientRect();
    if (x < box.left || x >= box.left + list.clientWidth || y < box.top || y >= box.bottom) return -1;
    const row = Math.floor((y - box.top + list.scrollTop) / ROW);
    return row < tab.rows.length ? row : -1;
  }

  function range(from: number, to: number) {
    const selected = new Set<number>();
    for (let r = Math.min(from, to); r <= Math.max(from, to); r++) selected.add(tab.rows[r]);
    tab.selected = selected;
  }

  function select(row: number, event: { shiftKey: boolean; ctrlKey: boolean }) {
    cursor = row;
    if (event.shiftKey) return range(anchor, row);
    anchor = row;
    if (event.ctrlKey) {
      const next = new Set(tab.selected);
      const i = tab.rows[row];
      if (!next.delete(i)) next.add(i);
      tab.selected = next;
    } else tab.selected = new Set([tab.rows[row]]);
  }

  function enter(row: number) {
    const i = tab.rows[row];
    // The list does not say whether a link leads to a folder or a file, so try to open it.
    if (i !== undefined && (tab.data.kinds[i] === DIR || tab.data.kinds[i] === 2)) {
      store.go(tab, join(tab.path, tab.data.names[i]));
    }
  }

  function key(event: KeyboardEvent) {
    const page = Math.max(1, Math.floor(list.clientHeight / ROW) - 1);
    const end = tab.rows.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: cursor + 1, ArrowUp: cursor - 1, PageDown: cursor + page, PageUp: cursor - page, Home: 0, End: end,
    };
    if (event.altKey) return;
    if (event.key in moves && end >= 0) {
      const row = Math.max(0, Math.min(end, tab.selected.size ? moves[event.key] : cursor));
      select(row, { shiftKey: event.shiftKey, ctrlKey: false });
      const top = row * ROW;
      if (top < list.scrollTop) list.scrollTop = top;
      else if (top + ROW > list.scrollTop + list.clientHeight) list.scrollTop = top + ROW - list.clientHeight;
    } else if (event.key === "Enter") enter(cursor);
    else if (event.key === "Backspace") store.go(tab, parent(tab.path));
    else if (event.key === "Escape") tab.selected = new Set();
    else if (event.key.toLowerCase() === "a" && event.ctrlKey) tab.selected = new Set(tab.rows);
    else return;
    event.preventDefault();
  }

  // --- Dragging ---
  function aim(x: number, y: number) {
    let next: typeof target = null;
    const row = rowAt(x, y);
    const i = tab.rows[row];
    if (row >= 0 && tab.data.kinds[i] === DIR && !(press && tab.selected.has(i))) {
      next = { row, path: join(tab.path, tab.data.names[i]) };
    }
    const crumb = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-crumb]");
    if (crumb && crumb.dataset.crumb !== tab.path) next = { row: -1, path: crumb.dataset.crumb! };
    if (next?.path === target?.path) return;
    document.querySelector(".crumb-target")?.classList.remove("crumb-target");
    if (next?.row === -1) crumb!.classList.add("crumb-target");
    target = next;
    markAll();
  }

  function clearTarget() {
    document.querySelector(".crumb-target")?.classList.remove("crumb-target");
    target = null;
    markAll();
  }
  function endIncoming() {
    incoming = false;
    clearTarget();
  }
  function endPress() {
    press = null;
    ghost = null;
    clearTarget();
  }

  function down(event: PointerEvent) {
    const row = rowAt(event.clientX, event.clientY);
    if (event.button !== 0) return;
    if (row < 0) {
      if (event.target === list && event.offsetX < list.clientWidth) tab.selected = new Set();
      return;
    }
    // Pressing a selected row keeps the selection, so that several items can be dragged.
    if (!tab.selected.has(tab.rows[row]) || event.ctrlKey || event.shiftKey) select(row, event);
    press = { x: event.clientX, y: event.clientY, dragging: false };
    list.setPointerCapture(event.pointerId);
  }

  function drag(event: PointerEvent) {
    if (!press) return;
    const { clientX: x, clientY: y } = event;
    if (!press.dragging) {
      if (!store.online || !tab.selected.size || Math.hypot(x - press.x, y - press.y) < 5) return;
      press.dragging = true;
      markAll();
    }
    // Leaving the window ends the in-app drag and starts the operating system's drag.
    if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) {
      endPress();
      list.releasePointerCapture(event.pointerId);
      void dragOut();
      return;
    }
    const [first] = tab.selected;
    ghost = { text: tab.selected.size > 1 ? `${tab.selected.size} öğe` : tab.data.names[first], x: x + 12, y: y + 8 };
    aim(x, y);
  }

  function up(event: PointerEvent) {
    if (!press) return;
    const { dragging } = press;
    const to = target?.path;
    endPress();
    if (!dragging) {
      const row = rowAt(event.clientX, event.clientY);
      if (row >= 0 && !event.ctrlKey && !event.shiftKey) select(row, event);
    } else if (to) void store.move(tab.server, tab.path, tab.selectedNames(), to);
  }

  async function dragOut() {
    const { data } = tab;
    const items = Array.from(tab.selected, (i) => ({
      name: data.names[i], is_dir: data.kinds[i] === DIR, size: data.sizes[i], modified: data.modified[i],
    }));
    try {
      await api.startDrag(tab.server, tab.path, items);
    } catch (error) {
      store.say(`Sürüklenemedi: ${failure(error).message}.`);
    }
  }

  function sortBy(column: SortKey) {
    tab.descending = tab.sort === column && !tab.descending;
    tab.sort = column;
    tab.scrollTop = 0;
  }
</script>

<section class={{ off: !store.online, incoming }} aria-label="Sunucudaki dosyalar">
  <div class="head">
    {#each COLUMNS as [column, label] (column)}
      <button class={{ num: column === "size" }} onclick={() => sortBy(column)}>
        {label}{tab.sort === column ? (tab.descending ? " ↓" : " ↑") : ""}
      </button>
    {/each}
  </div>
  <div
    class="list" bind:this={list} tabindex="0" role="listbox" aria-label="Dosyalar" aria-multiselectable="true"
    aria-activedescendant={tab.rows.length ? `row-${cursor}` : undefined}
    onscroll={scrolled} onkeydown={key} onpointerdown={down} onpointermove={drag} onpointerup={up}
    onpointercancel={endPress} ondblclick={(e) => enter(rowAt(e.clientX, e.clientY))}
  >
    <div style:height="{tab.rows.length * ROW}px"></div>
  </div>
  {#if !tab.rows.length && !tab.loading}
    <p class="empty">
      {#if tab.error}Klasör açılamadı: {tab.error}.
      {:else if tab.query}Bu klasörde "{tab.query}" ile eşleşen dosya yok.
      {:else}Bu klasör boş. Dosya yüklemek için buraya sürükle.{/if}
    </p>
  {/if}
</section>
{#if ghost}<div class="ghost" style:transform="translate({ghost.x}px, {ghost.y}px)">{ghost.text}</div>{/if}

<style>
  section { position: relative; flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .off { opacity: 0.65; }
  .head, .list :global(.row) {
    display: grid; grid-template-columns: minmax(140px, 1fr) 150px 90px minmax(90px, 170px) 96px; gap: 14px;
    padding: 0 12px;
  }
  .head { flex: none; height: 32px; margin: 0 12px 0 6px; border-bottom: 1px solid var(--line); color: #b3b5bd; }
  .head button { text-align: left; white-space: nowrap; overflow: hidden; }
  .head button:hover { color: var(--ink); }
  .head .num { text-align: right; }
  .list { position: relative; flex: 1; min-height: 0; overflow: hidden scroll; outline: none; contain: strict; }
  .incoming .list { box-shadow: inset 0 0 0 2px var(--accent); }
  .list::-webkit-scrollbar { width: 12px; }
  .list::-webkit-scrollbar-thumb { background: #4a4d57; border: 3px solid var(--bg); border-radius: 6px; min-height: 40px; }
  .list :global(.row) {
    position: absolute; left: 6px; right: 0; top: 0; height: 30px; line-height: 30px; contain: strict;
    border-radius: 5px; color: var(--soft);
  }
  .list :global(.row[hidden]) { display: none; }
  .list :global(.row > span) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list :global(.row > span:first-child) { color: var(--ink); }
  .list :global(.row > span:nth-child(3)) { text-align: right; }
  .list :global(.row:hover) { background: rgba(255, 255, 255, 0.04); }
  .list :global(.row.selected) { background: var(--selected); }
  .list:focus-visible :global(.row.selected) { box-shadow: inset 2px 0 0 var(--ink); }
  .list :global(.row.moving) { opacity: 0.45; }
  .list :global(.row.target) { background: var(--tint); }
  .list :global(.row b) {
    position: absolute; left: calc(100% - 640px); top: 0; padding: 0 8px; font-weight: 600; color: var(--accent);
    background: var(--tint);
  }
  .list :global(.row b:empty) { display: none; }
  .list :global(i) {
    display: inline-block; width: 16px; height: 16px; margin-right: 9px; vertical-align: -3px;
    background: url("/file.svg");
  }
  .list :global(i.dir) { background-image: url("/folder.svg"); }
  .list :global(i.link) { background-image: url("/link.svg"); }
  .empty {
    position: absolute; inset: 80px 24px auto; margin: 0; text-align: center; color: #b3b5bd; pointer-events: none;
    overflow-wrap: anywhere;
  }
  .ghost {
    position: fixed; z-index: 5; top: 0; left: 0; max-width: 320px; padding: 8px 14px; border-radius: 7px;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; pointer-events: none; font-weight: 600;
    background: var(--ink); color: var(--bg); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5);
  }
</style>
