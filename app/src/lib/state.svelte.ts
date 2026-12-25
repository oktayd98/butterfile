import { listen } from "@tauri-apps/api/event";
import {
  api, failure, DIR,
  type DragProgress, type Failure, type Group, type HostKeyQuestion, type Listing, type LoginQuestion, type OnConflict, type Places, type Server, type Servers,
  type ServerForm, type Transfer, type UpdatePhase,
} from "./api";
import { colorOf } from "./colors";
import { count, items, join, last, parent, time } from "./format";
import { arrange, type SortKey } from "./view";

const EMPTY: Listing = { parent: null, names: [], kinds: [], sizes: [], modified: [], modes: [], owners: [], owner_ids: [] };
/** Waits between retries after a lost connection. If all three fail, the user decides. */
const RETRY_DELAYS = [1000, 3000, 8000];

/** Fingerprints are shown in their own dialog; the banner states only the reason. */
const reason = (failed: Failure) =>
  failed.code === "hostKeyChanged" ? "the identity of the server has changed" : failed.message;

export const COMPUTER_WIDTH = 310;

let nextTab = 1;

/** A folder shown as a list: on a server or on this computer. */
export abstract class Pane {
  abstract readonly local: boolean;
  abstract readonly path: string;
  data = $state.raw<Listing>(EMPTY);
  loading = $state(false);
  /** Why this folder could not be opened. */
  error = $state<string | null>(null);
  query = $state("");
  sort = $state<SortKey>("name");
  descending = $state(false);
  rows = $derived(arrange(this.data, this.query, this.sort, this.descending));
  /** Indexes of the selected rows in `data`. */
  selected = $state.raw<ReadonlySet<number>>(new Set());
  scrollTop = 0;
  /** The latest requested read, so that a late old reply cannot replace a newer one. */
  request = 0;

  /** Item to select and scroll to once it is in the list. */
  reveal: string | null = null;

  /** Full path of item `i`. */
  abstract child(i: number): string;
  abstract go(path: string): void;
  abstract up(): void;

  selectedItems = () => Array.from(this.rows).filter((i) => this.selected.has(i));
  selectedNames = () => this.selectedItems().map((i) => this.data.names[i]);

  /** `keep`: the same folder is being refreshed; selection and scroll position are kept. */
  show(data: Listing, keep: boolean) {
    const names = keep ? new Set(this.selectedNames()) : null;
    if (!keep) {
      this.reveal = null;
      this.scrollTop = 0;
      this.query = "";
    }
    this.data = data;
    this.error = null;
    const selected = new Set<number>();
    if (names?.size) data.names.forEach((name, i) => names.has(name) && selected.add(i));
    this.selected = selected;
  }

  fail(message: string) {
    this.data = EMPTY;
    this.selected = new Set();
    this.error = message;
  }
}

export class Tab extends Pane {
  readonly local = false;
  readonly id = nextTab++;
  readonly server: string;
  history = $state.raw<string[]>([]);
  at = $state(0);
  path = $derived(this.history[this.at] ?? "/");

  constructor(server: string) {
    super();
    this.server = server;
  }

  child = (i: number) => join(this.path, this.data.names[i]);
  go = (path: string) => store.go(this, path);
  up = () => this.go(parent(this.path));
}

/** The files of this computer. The empty path is the top: well-known folders and drives. */
export class Computer extends Pane {
  readonly local = true;
  path = $state("");
  places = $state.raw<Places | null>(null);
  opened = false;
  #top: { name: string; path: string }[] = [];

  async open() {
    this.opened = true;
    await this.readPlaces();
    this.path = this.places?.desktop ?? this.places?.home ?? "";
    await this.load();
  }

  async readPlaces() {
    const places = (this.places = await api.places());
    const named: [string, string | null][] = [
      ["Desktop", places.desktop], ["Documents", places.documents], ["Downloads", places.downloads], ["Home", places.home],
    ];
    this.#top = [
      ...named.flatMap(([name, path]) => (path ? [{ name, path }] : [])),
      ...places.roots.map((path) => ({ name: last(path), path })),
    ];
  }

  /** The name Explorer or Finder would show for a folder. */
  title(path: string): string {
    const known = this.#top.find((place) => place.path === path);
    if (known) return known.name;
    return path.split(this.places?.separator ?? "/").filter(Boolean).at(-1) ?? path;
  }

  child = (i: number) => {
    if (!this.path) return this.#top[i].path;
    const separator = this.places!.separator;
    return this.path + (this.path.endsWith(separator) ? "" : separator) + this.data.names[i];
  };
  go = (path: string) => {
    this.path = path;
    void this.load();
  };
  up = () => {
    if (this.path) this.go(this.data.parent ?? "");
  };

  async load(keep = false) {
    const request = ++this.request;
    this.loading = true;
    try {
      let data: Listing;
      if (this.path) data = await api.listComputer(this.path);
      else {
        await this.readPlaces();
        const names = this.#top.map((place) => place.name);
        const zeros = names.map(() => 0);
        data = { parent: null, names, kinds: names.map(() => DIR), sizes: zeros, modified: zeros, modes: zeros, owners: [""], owner_ids: zeros };
      }
      if (request === this.request) this.show(data, keep);
    } catch (error) {
      if (request === this.request) this.fail(failure(error).message);
    } finally {
      if (request === this.request) this.loading = false;
    }
  }
}

export interface Toast { text: string; actions: { label: string; run: () => void }[] }
export interface Link { state: "connecting" | "on" | "retrying" | "off"; attempt: number; message: string; since: string }
export interface DragOut { id: number; server: string; name: string; done: number; total: number; state: "running" | "failed" | "done" | "cancelled"; message: string | null }

class Store {
  groups = $state.raw<Group[]>([]);
  /** Servers that are in no group. */
  ungrouped = $state.raw<Server[]>([]);
  /** Why the settings file could not be read. */
  broken = $state<string | null>(null);
  ready = $state(false);
  tabs = $state.raw<Tab[]>([]);
  tab = $state.raw<Tab | null>(null);
  links = $state<Record<string, Link>>({});
  panel = $state(true);
  /** The panel with the files of this computer. */
  computer = new Computer();
  computerShown = $state(false);
  computerWidth = $state(Number(localStorage.getItem("computerWidth")) || COMPUTER_WIDTH);
  view = $state<"terminal" | "transfers">("terminal");
  transfers = $state.raw<Transfer[]>([]);
  dragOuts = $state.raw<DragOut[]>([]);
  toast = $state.raw<Toast | null>(null);
  /** The open server dialog: the server being edited, or `null` for a new one, which starts in `group`. */
  dialog = $state.raw<{ server: Server | null; group?: string } | null>(null);
  /** The open group dialog: the group being edited, or `null` for a new one, which starts with `server`. */
  grouping = $state.raw<{ group: Group | null; server?: string } | null>(null);
  /** Whether the address bar shows a field for typing a path. */
  typing = $state(false);
  /** The open "new folder" or "new file" (`old` is null) or "rename" dialog. */
  naming = $state.raw<{ tab: Tab; path: string; old: string | null; isDir: boolean } | null>(null);
  /** A move that waits for an answer: `conflicts` are files that already exist in `to`. */
  replacing = $state.raw<{ server: string; from: string; names: string[]; to: string; conflicts: string[] } | null>(null);
  /** The open "delete" dialog. The names are fixed when it opens. */
  removing = $state.raw<{ tab: Tab; path: string; names: string[]; folders: number; links: number } | null>(null);
  /** The open "permissions" dialog. */
  permitting = $state.raw<{ tab: Tab; path: string; names: string[]; folders: number } | null>(null);
  /** Whether the settings dialog is open. */
  settings = $state(false);
  update = $state.raw<UpdatePhase>({ kind: "unknown" });
  /** Files open in windows of their own. */
  files = $state.raw<{ server: string; dirty: boolean }[]>([]);
  questions = $state.raw<HostKeyQuestion[]>([]);
  logins = $state.raw<LoginQuestion[]>([]);
  /** The transfer whose existing files the user is deciding about. */
  deciding = $state<number | null>(null);
  /** The question before closing the app: how many transfers are running. */
  closing = $state<number | null>(null);
  changedKey = $state.raw<{ server: Server; expected: string; presented: string } | null>(null);

  servers = $derived(
    new Map<string, { server: Server; group: Group | null }>([
      ...this.groups.flatMap((group) => group.servers.map((server) => [server.id, { server, group }] as const)),
      ...this.ungrouped.map((server) => [server.id, { server, group: null }] as const),
    ]),
  );
  color = $derived(this.tab ? colorOf(this.servers.get(this.tab.server)?.group?.color ?? "gray") : null);
  link = $derived(this.tab ? this.links[this.tab.server] : undefined);
  online = $derived(this.link?.state === "on");
  active = $derived(
    this.transfers.filter((t) => t.state === "running" || t.state === "waiting" || t.state === "paused").length +
      this.dragOuts.filter((d) => d.state === "running").length,
  );

  #connecting = new Map<string, Promise<string>>();
  #toastTimer = 0;

  async start() {
    await Promise.all([
      listen<HostKeyQuestion>("host-key", ({ payload }) => (this.questions = [...this.questions, payload])),
      listen<LoginQuestion>("login-question", ({ payload }) => (this.logins = [...this.logins, payload])),
      listen<number>("login-question-closed", ({ payload }) => (this.logins = this.logins.filter((q) => q.question !== payload))),
      listen<number>("ask-close", ({ payload }) => (this.closing = payload)),
      listen<string>("disconnected", ({ payload }) => this.#lost(payload)),
      listen<Transfer>("transfer", ({ payload }) => this.#transferred(payload)),
      listen<{ server: string; dirty: boolean }[]>("files", ({ payload }) => {
        const before = this.files;
        this.files = payload;
        for (const { server } of before) this.#settle(server);
      }),
      listen<{ server: string; path: string }>("saved", ({ payload }) => this.#reload(payload.server, parent(payload.path))),
      listen<UpdatePhase>("update", ({ payload }) => (this.update = payload)),
      listen<DragProgress>("drag-out", ({ payload }) => this.#dragged(payload)),
    ]);
    try {
      this.#show(await api.loadSettings());
    } catch (error) {
      this.broken = failure(error).message;
    }
    this.ready = true;
  }

  name = (server: string) => this.servers.get(server)?.server.name ?? "";

  say(text: string, actions: Toast["actions"] = [], ms = 8000) {
    clearTimeout(this.#toastTimer);
    this.toast = { text, actions };
    this.#toastTimer = window.setTimeout(() => (this.toast = null), ms);
  }

  /** Restarting cuts off running transfers, so those need a second click. */
  async restartToUpdate(sure = false) {
    const dirty = this.files.filter((file) => file.dirty).length;
    if (dirty && !sure) {
      return this.say(`${items(dirty, "open file")} ${dirty === 1 ? "has" : "have"} changes that are not saved. Save them first.`, [
        { label: "Restart anyway", run: () => void this.restartToUpdate(true) },
      ]);
    }
    if (this.active && !sure) {
      return this.say(`${items(this.active, "transfer")} still running. Restarting stops ${this.active === 1 ? "it" : "them"}.`, [
        { label: "Restart anyway", run: () => void this.restartToUpdate(true) },
      ]);
    }
    try {
      await api.restartToUpdate();
    } catch (error) {
      this.say(`Could not install the update: ${failure(error).message}`);
    }
  }

  // --- Connection ---

  #connect(server: string): Promise<string> {
    let running = this.#connecting.get(server);
    if (!running) {
      running = api.connect(server).finally(() => this.#connecting.delete(server));
      this.#connecting.set(server, running);
    }
    return running;
  }

  /** Connects; on failure shows the reason to the user and returns `null`. */
  async #open(server: string): Promise<string | null> {
    const before = this.links[server];
    if (before?.state !== "on") this.links[server] = { state: "connecting", attempt: 0, message: "", since: before?.since ?? "" };
    try {
      const home = await this.#connect(server);
      this.links[server] = { state: "on", attempt: 0, message: "", since: "" };
      return home;
    } catch (error) {
      const failed = failure(error);
      if (this.tabs.some((t) => t.server === server)) {
        this.links[server] = { state: "off", attempt: 0, message: reason(failed), since: before?.since ?? "" };
      } else {
        delete this.links[server];
      }
      this.#explain(server, failed);
      return null;
    }
  }

  #explain(server: string, failed: Failure) {
    const saved = this.servers.get(server)?.server;
    if (!saved || failed.code === "rejected") return;
    if (failed.code === "hostKeyChanged") {
      this.changedKey = { server: saved, expected: failed.expected!, presented: failed.presented! };
      return;
    }
    const edit = { label: "Edit", run: () => (this.dialog = { server: saved }) };
    this.say(`Could not connect to ${saved.name}: ${failed.message}.`, [edit], 15000);
  }

  /** A server picked from the list: switches to its open tab, or connects and opens one. */
  async openServer(server: string) {
    const open = this.tabs.find((t) => t.server === server);
    if (open) this.tab = open;
    else await this.newTab(server);
  }

  async newTab(server: string) {
    if (this.links[server]?.state === "connecting") return;
    const home = await this.#open(server);
    if (home === null) return;
    const tab = new Tab(server);
    tab.history = [home];
    this.tabs = [...this.tabs, tab];
    this.tab = tab;
    await this.load(tab);
  }

  closeTab(tab: Tab) {
    const at = this.tabs.indexOf(tab);
    this.tabs = this.tabs.filter((t) => t !== tab);
    if (this.tab === tab) this.tab = this.tabs[Math.min(at, this.tabs.length - 1)] ?? null;
    if (!this.tabs.some((t) => t.server === tab.server) && !this.#busy(tab.server)) this.#drop(tab.server);
  }

  /** After the last tab closes, the connection stays open for running transfers and open files. */
  #busy = (server: string) =>
    this.files.some((f) => f.server === server) ||
    this.transfers.some((t) => t.server === server && ["running", "waiting", "paused"].includes(t.state)) ||
    this.dragOuts.some((d) => d.server === server && d.state === "running");

  #drop(server: string) {
    delete this.links[server];
    void api.disconnect(server);
  }

  #lost(server: string) {
    if (!this.tabs.some((t) => t.server === server)) {
      delete this.links[server];
      return;
    }
    const since = time(new Date());
    this.links[server] = { state: "retrying", attempt: 1, message: "", since };
    void this.#recover(server, since);
  }

  async #recover(server: string, since: string) {
    const waiting = () => this.links[server]?.state === "retrying" && this.links[server].since === since;
    for (let i = 0; i < RETRY_DELAYS.length; i++) {
      this.links[server] = { state: "retrying", attempt: i + 1, message: "", since };
      await new Promise((done) => setTimeout(done, RETRY_DELAYS[i]));
      if (!waiting()) return;
      try {
        await this.#connect(server);
        if (waiting()) this.#restored(server);
        return;
      } catch (error) {
        if (!waiting()) return;
        const failed = failure(error);
        const final = ["auth", "key", "rejected", "hostKeyChanged", "settings", "vault"].includes(failed.code);
        if (final || i === RETRY_DELAYS.length - 1) {
          this.links[server] = { state: "off", attempt: i + 1, message: reason(failed), since };
          if (final) this.#explain(server, failed);
          return;
        }
      }
    }
  }

  #restored(server: string) {
    this.links[server] = { state: "on", attempt: 0, message: "", since: "" };
    for (const tab of this.tabs) if (tab.server === server) void this.load(tab, true);
  }

  async reconnect(server: string) {
    if ((await this.#open(server)) !== null) this.#restored(server);
  }

  async trustChanged() {
    const changed = this.changedKey;
    if (!changed) return;
    this.changedKey = null;
    try {
      await api.trustChangedKey(changed.server.id, changed.presented);
    } catch (error) {
      return this.say(failure(error).message);
    }
    if (this.tabs.some((t) => t.server === changed.server.id)) await this.reconnect(changed.server.id);
    else await this.newTab(changed.server.id);
  }

  answer(question: HostKeyQuestion, accept: boolean) {
    this.questions = this.questions.filter((q) => q !== question);
    void api.answerHostKey(question.question, accept);
  }

  // --- Folders ---

  /** `reveal`: the item to select in the new list. */
  async load(tab: Tab, keep = false, reveal: string | null = null) {
    const request = ++tab.request;
    const path = tab.path;
    tab.loading = true;
    try {
      const data = await api.list(tab.server, path);
      if (request !== tab.request) return;
      if (reveal !== null) tab.selected = new Set();
      tab.show(data, keep);
      if (reveal !== null) tab.reveal = reveal;
    } catch (error) {
      if (request !== tab.request) return;
      const failed = failure(error);
      // If the connection is lost, the last list stays on screen and the banner explains the state.
      if (failed.code === "closed" || this.links[tab.server]?.state !== "on") return;
      tab.fail(failed.message);
    } finally {
      if (request === tab.request) tab.loading = false;
    }
  }

  go(tab: Tab, path: string, reveal: string | null = null) {
    if (!this.online || path === tab.path) return;
    tab.history = [...tab.history.slice(0, tab.at + 1), path];
    tab.at++;
    void this.load(tab, false, reveal);
  }

  /**
   * Opens a path the user typed; for a file, its folder with the file selected. Returns `false`, and
   * stays in the open folder, if that is not possible.
   */
  async visit(tab: Tab, typed: string): Promise<boolean> {
    try {
      const { path, folder } = await api.findPath(tab.server, tab.path, typed);
      if (this.tab !== tab || !this.online) return true;
      const open = folder ? path : parent(path);
      const name = folder ? null : last(path);
      if (open !== tab.path) this.go(tab, open, name);
      else {
        if (name !== null) tab.query = "";
        void this.load(tab, true, name);
      }
      return true;
    } catch (error) {
      const failed = failure(error);
      this.say(failed.code === "notFound" ? `There is nothing at "${typed.trim()}".` : `Could not open "${typed.trim()}": ${failed.message}.`);
      return false;
    }
  }

  /** Opens item `i`: a folder in the list, a file in its own window. */
  async enter(tab: Tab, i: number) {
    const path = tab.child(i);
    const kind = tab.data.kinds[i];
    if (kind === DIR) return this.go(tab, path);
    // 3: devices and the like, which have no content to show.
    if (!this.online || kind === 3) return;
    try {
      // The list does not say whether a link leads to a folder or a file.
      if (!(await api.openFile(tab.server, path, kind === 2))) this.go(tab, path);
    } catch (error) {
      this.say(`Could not open "${tab.data.names[i]}": ${failure(error).message}.`);
    }
  }

  step(tab: Tab, by: number) {
    if (!this.online || !tab.history[tab.at + by]) return;
    tab.at += by;
    void this.load(tab);
  }

  #reload(server: string, ...paths: string[]) {
    for (const tab of this.tabs) if (tab.server === server && paths.includes(tab.path)) void this.load(tab, true);
  }

  /** `overwrite`: the files the user agreed to overwrite. */
  async move(server: string, from: string, names: string[], to: string, { undo = true, overwrite = [] as string[] } = {}) {
    if (from === to || !names.length) return;
    try {
      const { names: moved, failure: failed, conflicts, blocked } = await api.move(server, from, names, to, overwrite);
      const [taken] = blocked.length || undo ? blocked : conflicts;
      if (taken) {
        const why = blocked.length ? "Folders are not merged or overwritten." : "The move was not undone.";
        return this.say(`Could not move: "${taken}" already exists in ${last(to)}. ${why}`);
      }
      if (conflicts.length) {
        this.replacing = { server, from, names, to, conflicts };
        return;
      }
      this.#reload(server, from, to);
      const what = moved.length === 1 ? `"${moved[0]}"` : items(moved.length);
      const back = { label: "Undo", run: () => void this.move(server, to, moved, from, { undo: false }) };
      // Moving back would not bring back the overwritten files.
      if (overwrite.length) undo = false;
      if (failed) {
        const stopped = names[moved.length];
        const why = failed.code === "exists" ? `"${stopped}" already exists there` : failed.message;
        const before = moved.length ? `Moved ${what}, then stopped: ` : "Could not move: ";
        this.say(`${before}${why}.`, undo && moved.length ? [back] : []);
      } else if (undo || overwrite.length) {
        this.say(`Moved ${what} to ${last(to)}.`, undo ? [back] : []);
      } else {
        this.say("The move was undone.");
      }
    } catch (error) {
      this.say(`Could not move: ${failure(error).message}.`);
    }
  }

  // --- Changing files on the server ---

  /** S3 has no terminal and no permissions. */
  isS3 = (server: string | undefined) => this.servers.get(server ?? "")?.server.login.kind === "s3";

  /** A new folder, or with `isDir` false a new empty file. */
  askNew(tab: Tab, isDir: boolean) {
    if (this.online && !tab.error) this.naming = { tab, path: tab.path, old: null, isDir };
  }

  askPermissions(tab: Tab) {
    const items = tab.selectedItems();
    if (!this.online || this.isS3(tab.server) || !items.length) return;
    const folders = items.filter((i) => tab.data.kinds[i] === DIR).length;
    this.permitting = { tab, path: tab.path, names: tab.selectedNames(), folders };
  }

  /** Copies the full paths of the selected items, one on each line, or the path of the open folder. */
  async copyPath(tab: Tab) {
    const paths = tab.selected.size ? tab.selectedItems().map(tab.child) : [tab.path];
    try {
      await navigator.clipboard.writeText(paths.join("\n"));
      this.say(paths.length === 1 ? `Copied ${paths[0]}` : `Copied ${items(paths.length, "path")}.`, [], 3000);
    } catch {
      this.say("The path could not be copied.");
    }
  }

  askRename(tab: Tab) {
    const [i, ...more] = tab.selectedItems();
    if (!this.online || i === undefined || more.length) return;
    if (this.isS3(tab.server) && tab.data.kinds[i] === DIR) return this.say("Folders on S3 cannot be renamed yet.");
    this.naming = { tab, path: tab.path, old: tab.data.names[i], isDir: tab.data.kinds[i] === DIR };
  }

  askRemove(tab: Tab) {
    const items = tab.selectedItems();
    if (!this.online || !items.length) return;
    const of = (kind: number) => items.filter((i) => tab.data.kinds[i] === kind).length;
    this.removing = { tab, path: tab.path, names: tab.selectedNames(), folders: of(DIR), links: of(2) };
  }

  /** Throws if it fails, so that the dialog can stay open and show the reason. */
  async applyName(name: string) {
    const { tab, path, old, isDir } = this.naming!;
    if (name !== old) {
      if (old === null) {
        await (isDir ? api.createFolder : api.createFile)(tab.server, path, name);
        tab.query = "";
      } else await api.rename(tab.server, path, old, name);
      tab.reveal = name;
      this.#reload(tab.server, path);
    }
    this.naming = null;
  }

  /** `set` and `clear`: bits to turn on and off. Throws if nothing could be changed. */
  async applyPermissions(set: number, clear: number) {
    const { tab, path, names } = this.permitting!;
    const { count: changed, failure: failed } = await api.changePermissions(tab.server, path, names, set, clear);
    if (failed && !changed) throw failed;
    this.permitting = null;
    if (failed) this.say(`Changed the permissions of ${count(changed)} of ${items(names.length)}: ${failed.message}.`, [], 15000);
    this.#reload(tab.server, path);
  }

  async remove(onProgress: (done: number, total: number) => void) {
    const { tab, path, names } = this.removing!;
    let gone = 0;
    try {
      const finished = await api.remove(tab.server, path, names, (done, total) => {
        gone = done;
        onProgress(done, total);
      });
      if (!finished) this.say(`Stopped. ${items(gone)} deleted before that.`);
      else this.say(names.length === 1 ? `Deleted "${names[0]}".` : `Deleted ${items(names.length)}.`);
    } catch (error) {
      const before = gone ? ` ${items(gone)} deleted before that.` : "";
      this.say(`Could not delete: ${failure(error).message}.${before}`, [], 15000);
    }
    this.removing = null;
    this.#reload(tab.server, path);
  }

  // --- This computer ---

  toggleComputer() {
    this.computerShown = !this.computerShown;
    if (!this.computerShown) return;
    if (this.computer.opened) void this.computer.load(true);
    else this.computer.open().catch((error) => this.computer.fail(failure(error).message));
  }

  /** Where "Download" puts files: the folder open in the computer panel, else the downloads folder. */
  async downloadFolder(): Promise<string | null> {
    if (this.computerShown && this.computer.path) return this.computer.path;
    if (!this.computer.places) await this.computer.readPlaces();
    return this.computer.places?.downloads ?? this.computer.places?.home ?? null;
  }

  // --- Transfers ---

  async #transfer(start: () => Promise<unknown>, failed: string) {
    this.panel = true;
    this.view = "transfers";
    try {
      await start();
    } catch (error) {
      this.say(`${failed}: ${failure(error).message}.`);
    }
  }

  async upload(tab: Tab, paths: string[], to: string) {
    if (paths.length) await this.#transfer(() => api.upload(tab.server, paths, to), "Could not upload");
  }

  /** Without `to`, files go to `downloadFolder()`. */
  async download(tab: Tab, names: string[], to?: string) {
    const from = tab.path;
    if (!names.length) return;
    await this.#transfer(async () => {
      const folder = to ?? (await this.downloadFolder());
      if (!folder) throw "there is no folder to download to";
      await api.download(tab.server, from, names, folder);
    }, "Could not download");
  }

  async retry(transfer: Transfer, onConflict: OnConflict | null = null) {
    try {
      await api.retry(transfer.id, onConflict);
    } catch (error) {
      this.say(`Could not try again: ${failure(error).message}.`);
    }
  }

  forget(id: number) {
    this.transfers = this.transfers.filter((t) => t.id !== id);
    void api.steer(id, "forget");
  }

  forgetDrag(id: number) {
    this.dragOuts = this.dragOuts.filter((d) => d.id !== id);
  }

  #transferred(next: Transfer) {
    const at = this.transfers.findIndex((t) => t.id === next.id);
    this.transfers = at < 0 ? [next, ...this.transfers] : this.transfers.with(at, next);
    if (next.state === "running" || next.state === "waiting" || next.state === "paused") return;
    if (next.direction === "upload") this.#reload(next.server, next.to);
    else if (this.computerShown && this.computer.path === next.to) void this.computer.load(true);
    this.#settle(next.server);
  }

  #dragged(event: DragProgress) {
    const before = this.dragOuts.find((d) => d.id === event.id);
    const state = event.message ? "failed" : event.finished === null ? "running" : event.finished ? "done" : "cancelled";
    const next: DragOut = {
      id: event.id,
      server: event.server,
      name: event.remote ? last(event.remote) : (before?.name ?? ""),
      done: event.remote ? event.done : (before?.done ?? 0),
      total: event.remote ? event.total : (before?.total ?? 0),
      state: before?.state === "failed" ? "failed" : state,
      message: event.message ?? before?.message ?? null,
    };
    if (!before && !event.remote) return;
    this.dragOuts = before ? this.dragOuts.map((d) => (d === before ? next : d)) : [next, ...this.dragOuts];
    if (!before) {
      this.panel = true;
      this.view = "transfers";
    }
    if (next.state !== "running") this.#settle(event.server);
  }

  #settle(server: string) {
    if (!this.tabs.some((t) => t.server === server) && !this.#busy(server)) this.#drop(server);
  }

  // --- Saved servers ---

  #show(servers: Servers) {
    this.groups = servers.groups;
    this.ungrouped = servers.ungrouped;
  }

  async save(form: ServerForm, connect: boolean) {
    const saved = await api.saveServer(form);
    this.#show(saved);
    this.dialog = null;
    if (!connect) return;
    // An edited server must not stay connected with its old details.
    if (form.id && this.tabs.some((t) => t.server === form.id)) {
      await api.disconnect(form.id);
      delete this.links[form.id];
      await this.reconnect(form.id);
    } else await this.openServer(saved.id);
  }

  async removeServer(server: Server) {
    for (const tab of this.tabs.filter((t) => t.server === server.id)) this.closeTab(tab);
    try {
      this.#show(await api.deleteServer(server.id));
      this.dialog = null;
    } catch (error) {
      this.say(`Could not delete: ${failure(error).message}.`);
    }
  }

  /** `group`: null takes the server out of its group. */
  async moveServer(server: string, group: string | null) {
    try {
      this.#show(await api.moveServer(server, group));
    } catch (error) {
      this.say(`Could not move the server: ${failure(error).message}.`);
    }
  }

  /** Another group with this name. */
  groupNamed = (name: string, except?: string) =>
    this.groups.find((g) => g.id !== except && g.name.toLowerCase() === name.toLowerCase());

  /** Throws if it fails, so that the dialog can stay open and show the reason. */
  async saveGroup(id: string | null, name: string, color: string, servers: string[]) {
    this.#show(await api.saveGroup(id, name, color, servers));
    this.grouping = null;
  }

  async moveGroup(group: Group, down: boolean) {
    try {
      this.#show(await api.moveGroup(group.id, down));
    } catch (error) {
      this.say(`Could not move the group: ${failure(error).message}.`);
    }
  }

  async removeGroup(group: Group) {
    try {
      this.#show(await api.deleteGroup(group.id));
    } catch (error) {
      this.say(`Could not delete the group: ${failure(error).message}.`);
    }
  }

  toggleGroup(group: Group) {
    const open = !group.open;
    this.groups = this.groups.map((g) => (g === group ? { ...g, open } : g));
    void api.setGroupOpen(group.id, open);
  }
}

export const store = new Store();
export { DIR };
