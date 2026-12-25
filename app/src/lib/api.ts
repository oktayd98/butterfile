import { Channel, invoke } from "@tauri-apps/api/core";

export type Login = { kind: "password" } | { kind: "key"; path: string }
  /** Here `host` is the address of the service, empty for Amazon's, and `user` the id of the access key. */
  | { kind: "s3"; region: string; bucket: string };
export interface Server { id: string; name: string; host: string; port: number; user: string; login: Login }
export interface Group { id: string; name: string; color: string; open: boolean; servers: Server[] }

/** `ungrouped`: servers that are in no group. */
export interface Servers { groups: Group[]; ungrouped: Server[] }

/** `Failure` on the Rust side: `code` selects the behavior, `message` is shown to the user. */
export interface Failure { code: string; message: string; expected?: string; presented?: string }

export interface ServerForm {
  id: string | null; name: string; host: string; port: number; user: string; login: Login;
  secret: string | null; group: string | null; newGroup: { name: string; color: string } | null;
}

export interface Listing {
  parent: string | null;
  names: string[]; kinds: number[]; sizes: number[]; modified: number[];
  modes: number[]; owners: string[]; owner_ids: number[];
}

/** Well-known folders of this computer; missing ones are `null`. */
export interface Places {
  desktop: string | null; documents: string | null; downloads: string | null; home: string | null;
  roots: string[]; separator: string;
}

export interface HostKeyQuestion {
  question: number; server: string; host: string; port: number; algorithm: string; fingerprint: string;
}

/** What a server wants to know during a login; the texts come from the server. */
export interface LoginQuestion {
  question: number; server: string; title: string; instructions: string; prompts: { text: string; echo: boolean }[];
}

export type TransferState = "waiting" | "running" | "paused" | "conflict" | "failed" | "cancelled" | "done";
export interface Transfer {
  id: number; direction: "upload" | "download"; server: string; name: string; to: string; state: TransferState;
  done: number; total: number; filesDone: number; filesTotal: number; message: string | null;
  /** Files left out because they exist at the target. */
  skipped: number;
  /** Filled only in the state "conflict", with at most 200 files. */
  conflicts: Conflict[];
}

/** A file that exists at the target. Dates are Unix times in seconds. */
export interface Conflict { name: string; size: number; modified: number | null; oldSize: number; oldModified: number | null }
export type OnConflict = "overwrite" | "newer" | "skip";

export interface DragProgress {
  id: number; server: string; remote: string | null; done: number; total: number;
  message: string | null; finished: boolean | null;
}

export interface Dragged { name: string; is_dir: boolean; size: number; modified: number }

export type UpdatePhase =
  | { kind: "unknown" } | { kind: "checking" } | { kind: "upToDate" }
  | { kind: "downloading"; version: string; done: number; total: number | null }
  | { kind: "ready"; version: string } | { kind: "failed"; message: string };

export type Theme = "dark" | "light" | "system";

export const DIR = 0;

export function failure(error: unknown): Failure {
  if (error && typeof error === "object" && "code" in error) return error as Failure;
  return { code: "failed", message: String(error) };
}

async function listing(command: string, args: Record<string, string>): Promise<Listing> {
  const answer = await invoke<Listing | string>(command, args);
  return typeof answer === "string" ? JSON.parse(answer) : answer;
}

/** Commands of a file window; they act on the file of the window that calls them. */
export const file = {
  info: () => invoke<{ server: string; path: string; kind: "text" | "image" | "media" }>("file_info"),
  size: () => invoke<number>("file_size"),
  read: async () => new Uint8Array(await invoke<ArrayBuffer | number[]>("read_file")),
  write: (content: Uint8Array, overwrite: boolean) =>
    invoke<void>("write_file", content, { headers: overwrite ? { overwrite: "1" } : {} }),
  mark: (dirty: boolean) => invoke<void>("mark_file", { dirty }),
  close: () => invoke<void>("close_file"),
  keep: () => invoke<void>("keep_file"),
};

export const api = {
  loadSettings: () => invoke<Servers>("load_settings"),
  saveServer: (form: ServerForm) => invoke<Servers & { id: string }>("save_server", { form }),
  deleteServer: (id: string) => invoke<Servers>("delete_server", { id }),
  moveServer: (id: string, group: string | null) => invoke<Servers>("move_server", { id, group }),
  /** `id`: null adds a group. `servers` are all of its servers; the ones left out lose their group. */
  saveGroup: (id: string | null, name: string, color: string, servers: string[]) =>
    invoke<Servers>("save_group", { id, name, color, servers }),
  moveGroup: (id: string, down: boolean) => invoke<Servers>("move_group", { id, down }),
  deleteGroup: (id: string) => invoke<Servers>("delete_group", { id }),
  setGroupOpen: (id: string, open: boolean) => invoke<void>("set_group_open", { id, open }),
  connect: (server: string) => invoke<string>("connect", { server }),
  disconnect: (server: string) => invoke<void>("disconnect", { server }),
  answerHostKey: (question: number, accept: boolean) => invoke<void>("answer_host_key", { question, accept }),
  trustChangedKey: (server: string, fingerprint: string) =>
    invoke<void>("trust_changed_key", { server, fingerprint }),
  list: (server: string, path: string) => listing("list", { server, path }),
  listComputer: (path: string) => listing("list_computer", { path }),
  sshKeys: () => invoke<string[]>("ssh_keys"),
  /** Resolves to `null` if the user closes the file window. */
  browseKey: () => invoke<string | null>("browse_key"),
  places: () => invoke<Places>("places"),
  move: (server: string, from: string, names: string[], to: string, overwrite: string[]) =>
    invoke<{ names: string[]; failure: Failure | null; conflicts: string[]; blocked: string[] }>(
      "move_entries", { server, from, names, to, overwrite },
    ),
  createFolder: (server: string, path: string, name: string) => invoke<void>("create_folder", { server, path, name }),
  createFile: (server: string, path: string, name: string) => invoke<void>("create_file", { server, path, name }),
  /** Where `typed` leads from the folder `open`. Fails if nothing is there. */
  findPath: (server: string, open: string, typed: string) =>
    invoke<{ path: string; folder: boolean }>("find_path", { server, open, typed }),
  readPermissions: (server: string, path: string, names: string[]) =>
    invoke<number[]>("read_permissions", { server, path, names }),
  changePermissions: (server: string, path: string, names: string[], set: number, clear: number) =>
    invoke<{ count: number; failure: Failure | null }>("change_permissions", { server, path, names, set, clear }),
  rename: (server: string, path: string, from: string, to: string) =>
    invoke<void>("rename_entry", { server, path, from, to }),
  /** Resolves to `false` if it was stopped with `stopRemoval`. */
  remove: (server: string, path: string, names: string[], onProgress: (done: number, total: number) => void) => {
    const progress = new Channel<[number, number]>();
    progress.onmessage = ([done, total]) => onProgress(done, total);
    return invoke<boolean>("remove_entries", { server, path, names, progress });
  },
  stopRemoval: () => invoke<void>("stop_removal"),
  upload: (server: string, paths: string[], to: string) => invoke<number>("upload", { server, paths, to }),
  download: (server: string, from: string, names: string[], to: string) =>
    invoke<number>("download", { server, from, names, to }),
  steer: (id: number, action: "pause" | "resume" | "cancel" | "forget") =>
    invoke<void>("steer_transfer", { id, action }),
  retry: (id: number, onConflict: OnConflict | null) => invoke<void>("retry_transfer", { id, onConflict }),
  /** `answers`: null gives up the login. */
  answerLogin: (question: number, answers: string[] | null) => invoke<void>("answer_login", { question, answers }),
  stopAndClose: () => invoke<void>("stop_and_close"),
  /** Resolves to `false` if `path` is a link to a folder. */
  openFile: (server: string, path: string, link: boolean) => invoke<boolean>("open_file", { server, path, link }),
  startDrag: (server: string, from: string, items: Dragged[]) =>
    invoke<void>("start_drag", { server, from, items }),
  openTerminal: (server: string, columns: number, rows: number, onOutput: (bytes: Uint8Array) => void) => {
    const output = new Channel<ArrayBuffer | number[]>();
    output.onmessage = (data) => onOutput(new Uint8Array(data));
    return invoke<number>("open_terminal", { server, columns, rows, output });
  },
  writeTerminal: (id: number, data: string) => invoke<void>("write_terminal", { id, data }),
  resizeTerminal: (id: number, columns: number, rows: number) =>
    invoke<void>("resize_terminal", { id, columns, rows }),
  ackTerminal: (id: number, bytes: number) => invoke<void>("ack_terminal", { id, bytes }),
  closeTerminal: (id: number) => invoke<void>("close_terminal", { id }),
  theme: () => invoke<Theme>("theme"),
  setTheme: (theme: Theme) => invoke<void>("set_theme", { theme }),
  updateState: () => invoke<{ version: string; automatic: boolean; phase: UpdatePhase }>("update_state"),
  setAutomaticUpdates: (on: boolean) => invoke<void>("set_automatic_updates", { on }),
  checkForUpdates: () => invoke<void>("check_for_updates"),
  restartToUpdate: () => invoke<void>("restart_to_update"),
};
