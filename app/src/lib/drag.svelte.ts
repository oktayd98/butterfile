import { api, DIR, failure } from "./api";
import { items } from "./format";
import { store, type Pane, type Tab } from "./state.svelte";

/** A file list on screen that can take a drop. */
export interface Surface { pane: Pane; element: HTMLElement; rowAt: (x: number, y: number) => number }

/** `row` is -1 when the drop goes to the open folder of the pane or to `crumb` in the address bar. */
interface Target { pane: Pane; row: number; path: string; crumb: boolean }

/** One drag at a time: from a list in this window, or files coming in from another app. */
class Drag {
  source = $state.raw<Pane | null>(null);
  incoming = $state(false);
  ghost = $state.raw<{ text: string; x: number; y: number } | null>(null);
  target = $state.raw<Target | null>(null);
  hint = $derived(this.target?.pane.local ? "Download here" : this.incoming || this.source?.local ? "Upload here" : "Move here");

  #surfaces = new Set<Surface>();

  /** Returns a function that takes the list away again. */
  add(surface: Surface) {
    this.#surfaces.add(surface);
    return () => void this.#surfaces.delete(surface);
  }

  start(pane: Pane) {
    this.source = pane;
  }

  over(x: number, y: number) {
    const { selected, data } = this.source!;
    const [first] = selected;
    this.ghost = { text: selected.size > 1 ? items(selected.size) : data.names[first], x: x + 12, y: y + 8 };
    this.#aim(x, y);
  }

  #aim(x: number, y: number) {
    const next = this.#find(x, y);
    const now = this.target;
    if (next?.pane !== now?.pane || next?.path !== now?.path || next?.row !== now?.row || next?.crumb !== now?.crumb) this.target = next;
  }

  #find(x: number, y: number): Target | null {
    const { source } = this;
    const tab = store.tab;
    if (!tab || !store.online) return null;
    const fromComputer = this.incoming || !!source?.local;
    const under = document.elementFromPoint(x, y);
    const crumb = under?.closest<HTMLElement>("[data-crumb]")?.dataset.crumb;
    if (crumb && (fromComputer || crumb !== tab.path)) return { pane: tab, row: -1, path: crumb, crumb: true };
    for (const { pane, element, rowAt } of this.#surfaces) {
      if (!element.contains(under)) continue;
      // Files are not moved or copied within this computer; Explorer and Finder do that.
      if (pane.local && fromComputer) return null;
      const row = rowAt(x, y);
      const i = pane.rows[row];
      if (row >= 0 && pane.data.kinds[i] === DIR && !(pane === source && pane.selected.has(i))) {
        return { pane, row, path: pane.child(i), crumb: false };
      }
      return pane !== source && pane.path && !pane.error ? { pane, row: -1, path: pane.path, crumb: false } : null;
    }
    return this.incoming ? { pane: tab, row: -1, path: tab.path, crumb: false } : null;
  }

  drop() {
    const { source, target } = this;
    this.end();
    if (!source || !target) return;
    if (source.local) void store.upload(target.pane as Tab, source.selectedItems().map(source.child), target.path);
    else if (target.pane.local) void store.download(source as Tab, source.selectedNames(), target.path);
    else void store.move((source as Tab).server, source.path, source.selectedNames(), target.path);
  }

  end() {
    this.source = null;
    this.incoming = false;
    this.ghost = null;
    this.target = null;
  }

  enter(x: number, y: number) {
    this.incoming = true;
    this.#aim(x, y);
  }

  /** A drag that left the app and came back carries no file paths. */
  receive(paths: string[]) {
    const { target } = this;
    this.end();
    if (target) void store.upload(target.pane as Tab, paths, target.path);
  }

  /** Hands the selected items over to the operating system's drag. */
  async leave(tab: Tab) {
    const { data } = tab;
    const dragged = Array.from(tab.selected, (i) => ({
      name: data.names[i], is_dir: data.kinds[i] === DIR, size: data.sizes[i], modified: data.modified[i],
    }));
    this.end();
    try {
      await api.startDrag(tab.server, tab.path, dragged);
    } catch (error) {
      store.say(`Could not drag: ${failure(error).message}.`);
    }
  }
}

export const drag = new Drag();
