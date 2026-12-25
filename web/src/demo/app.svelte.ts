import {
  computer,
  databaseServer,
  find,
  isFolder,
  mediaBucket,
  shopServer,
  sorted,
  stagingServer,
  today,
  type File,
  type Folder,
  type Item,
} from './files';
import { prompt, run, type Shell } from './shell';

export type Color = 'red' | 'orange' | 'green' | 'teal' | 'blue' | 'purple' | 'pink' | 'gray';

export interface Server {
  id: string;
  name: string;
  kind: 'sftp' | 's3';
  group: string;
  root: Folder;
  home: string[];
  connected: boolean;
  shell: Shell;
  /** What the terminal shows. */
  lines: { prompt: string; text: string }[];
}

export interface Tab {
  server: Server;
  path: string[];
  history: string[][];
  at: number;
}

export type TransferState = 'running' | 'paused' | 'waiting' | 'done' | 'skipped' | 'cancelled';

export interface Transfer {
  id: number;
  name: string;
  way: string;
  /** From 0 to 100. */
  progress: number;
  state: TransferState;
  /** Set when a file with this name is there already. */
  conflict?: { added: File; there: File };
  finish: () => void;
}

export type Side = 'computer' | 'server';

/** How long a transfer takes here, in ms. It says nothing about the speed of the app. */
const DURATION = 1700;

let ids = 0;

/** A small imitation of the app, with made-up servers and files. */
export class DemoApp {
  groups = $state<{ id: string; name: string; color: Color; open: boolean }[]>([
    { id: 'production', name: 'Production', color: 'red', open: true },
    { id: 'staging', name: 'Staging', color: 'blue', open: true },
    { id: 'storage', name: 'Storage', color: 'teal', open: true },
  ]);
  servers = $state<Server[]>([]);
  tabs = $state<Tab[]>([]);
  current = $state(0);
  computer = $state<Folder>(computer());
  computerPath = $state<string[]>(['Shop']);
  computerShown = $state(false);
  panel = $state<'terminal' | 'transfers' | null>('terminal');
  transfers = $state<Transfer[]>([]);
  /** The transfer whose question is on the screen. */
  asking = $state<Transfer | null>(null);
  selected = $state<{ side: Side; name: string } | null>(null);
  opened = $state<{ file: File; path: string } | null>(null);
  query = $state('');

  constructor() {
    this.servers = [
      this.#server('web-01', 'sftp', 'production', shopServer(), ['var', 'www', 'shop']),
      this.#server('db-01', 'sftp', 'production', databaseServer(), ['home', 'deploy']),
      this.#server('staging-01', 'sftp', 'staging', stagingServer(), ['var', 'www', 'shop']),
      this.#server('shop-media', 's3', 'storage', mediaBucket(), []),
    ];
    this.open(this.servers[0]);
  }

  #server(name: string, kind: Server['kind'], group: string, root: Folder, home: string[]): Server {
    return {
      id: name,
      name,
      kind,
      group,
      root,
      home,
      connected: false,
      shell: { root, host: name, path: home },
      lines: [],
    };
  }

  get tab(): Tab {
    return this.tabs[this.current];
  }
  get group() {
    return this.groupOf(this.tab.server);
  }
  get folder(): Folder {
    return find(this.tab.server.root, this.tab.path)!;
  }
  get computerFolder(): Folder {
    return find(this.computer, this.computerPath)!;
  }
  get running() {
    return this.transfers.filter(({ state }) => state === 'running').length;
  }

  groupOf(server: Server) {
    return this.groups.find(({ id }) => id === server.group)!;
  }

  listed(side: Side): Item[] {
    const items = sorted((side === 'server' ? this.folder : this.computerFolder).items);
    const query = side === 'server' ? this.query.trim().toLowerCase() : '';
    return query ? items.filter(({ name }) => name.toLowerCase().includes(query)) : items;
  }

  // --- Servers and folders ---

  open(server: Server) {
    server.connected = true;
    this.query = '';
    this.selected = null;
    const at = this.tabs.findIndex((tab) => tab.server.id === server.id);
    if (at >= 0) {
      this.current = at;
      return;
    }
    this.tabs.push({ server, path: server.home, history: [server.home], at: 0 });
    this.current = this.tabs.length - 1;
  }

  close(index: number) {
    if (this.tabs.length === 1) return;
    this.tabs[index].server.connected = false;
    this.tabs.splice(index, 1);
    if (this.current >= index) this.current = Math.max(0, this.current - 1);
    this.selected = null;
  }

  go(path: string[]) {
    const { tab } = this;
    tab.history = [...tab.history.slice(0, tab.at + 1), path];
    tab.at += 1;
    tab.path = path;
    this.query = '';
    this.selected = null;
  }

  step(by: -1 | 1) {
    const { tab } = this;
    const path = tab.history[tab.at + by];
    if (!path) return;
    tab.at += by;
    tab.path = path;
    this.selected = null;
  }

  enter(side: Side, item: Item) {
    if (isFolder(item)) {
      if (side === 'server') this.go([...this.tab.path, item.name]);
      else this.computerPath = [...this.computerPath, item.name];
    } else if (side === 'server') {
      this.opened = {
        file: item,
        path: `${this.tab.server.name}: /${[...this.tab.path, item.name].join('/')}`,
      };
    }
  }

  // --- Transfers ---

  /** Copies an item to the folder that is open on the other side. */
  copy(from: Side, item: Item, into?: Folder) {
    const upload = from === 'computer';
    const target = into ?? (upload ? this.folder : this.computerFolder);
    const { name } = this.tab.server;
    const there = target.items.find((other) => other.name === item.name);
    const place = into?.name ?? (upload ? this.tab.path.at(-1) : undefined);
    this.transfers.unshift({
      id: ++ids,
      name: item.name,
      way: upload ? `My computer → ${name}${place ? `, ${place}` : ''}` : `${name} → My computer`,
      progress: 0,
      state: 'running',
      finish: () => {
        const at = target.items.findIndex((other) => other.name === item.name);
        const copy = { ...$state.snapshot(item), modified: today } as Item;
        if (at >= 0) target.items[at] = copy;
        else target.items.push(copy);
      },
    });
    const transfer = this.transfers[0];
    this.panel = 'transfers';
    if (there && !isFolder(there) && !isFolder(item)) {
      transfer.state = 'waiting';
      transfer.conflict = { added: item, there };
      this.asking = transfer;
    } else this.#run(transfer);
  }

  answer(transfer: Transfer, decision: 'overwrite' | 'skip' | 'later') {
    this.asking = null;
    if (decision === 'later') return;
    transfer.conflict = undefined;
    if (decision === 'overwrite') this.#run(transfer);
    else transfer.state = 'skipped';
  }

  togglePause(transfer: Transfer) {
    if (transfer.state === 'paused') this.#run(transfer);
    else transfer.state = 'paused';
  }

  remove(transfer: Transfer) {
    this.transfers = this.transfers.filter(({ id }) => id !== transfer.id);
  }

  #run(transfer: Transfer) {
    transfer.state = 'running';
    let before = performance.now();
    const step = (now: number) => {
      if (transfer.state !== 'running') return;
      transfer.progress = Math.min(100, transfer.progress + ((now - before) / DURATION) * 100);
      before = now;
      if (transfer.progress < 100) {
        requestAnimationFrame(step);
        return;
      }
      transfer.state = 'done';
      transfer.finish();
    };
    requestAnimationFrame(step);
  }

  // --- Terminal ---

  type(server: Server, line: string) {
    const shown = prompt(server.shell);
    if (line.trim() === 'clear') server.lines = [];
    else server.lines.push({ prompt: `${shown} ${line}`, text: run(server.shell, line) });
  }

  // --- Editor ---

  save(file: File, text: string) {
    file.text = text;
    file.size = text.length;
    file.modified = today;
  }
}
