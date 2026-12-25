<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { drag } from "./lib/drag.svelte";
  import { count, items, size } from "./lib/format";
  import { MAC, keys, mod } from "./lib/keys";
  import { DIR, store } from "./lib/state.svelte";
  import BottomPanel from "./ui/BottomPanel.svelte";
  import CloseDialog from "./ui/CloseDialog.svelte";
  import ConflictDialog from "./ui/ConflictDialog.svelte";
  import ComputerPane from "./ui/ComputerPane.svelte";
  import FileList from "./ui/FileList.svelte";
  import Icon from "./ui/Icon.svelte";
  import GroupDialog from "./ui/GroupDialog.svelte";
  import HostKeyDialog from "./ui/HostKeyDialog.svelte";
  import LoginDialog from "./ui/LoginDialog.svelte";
  import Logo from "./ui/Logo.svelte";
  import NameDialog from "./ui/NameDialog.svelte";
  import NavBar from "./ui/NavBar.svelte";
  import PermissionsDialog from "./ui/PermissionsDialog.svelte";
  import RemoveDialog from "./ui/RemoveDialog.svelte";
  import ReplaceDialog from "./ui/ReplaceDialog.svelte";
  import ServerDialog from "./ui/ServerDialog.svelte";
  import SettingsDialog from "./ui/SettingsDialog.svelte";
  import Sidebar from "./ui/Sidebar.svelte";
  import TitleBar from "./ui/TitleBar.svelte";
  import Warning from "./ui/Warning.svelte";

  onMount(() => {
    void store.start();
    const stop = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "leave") return drag.end();
      if (!store.online) return;
      // Tauri calls these physical pixels, but on macOS they are logical already.
      const scale = MAC ? 1 : devicePixelRatio;
      drag.enter(payload.position.x / scale, payload.position.y / scale);
      if (payload.type === "drop") drag.receive(payload.paths);
    });
    return () => void stop.then((off) => off());
  });

  const tab = $derived(store.tab);
  const link = $derived(store.link);
  const picked = $derived.by(() => {
    if (!tab?.selected.size) return "";
    let total = 0;
    for (const i of tab.selected) if (tab.data.kinds[i] !== DIR) total += tab.data.sizes[i];
    return `${count(tab.selected.size)} selected${total ? `, ${size(total)}` : ""}`;
  });

  const deciding = $derived(store.transfers.find((t) => t.id === store.deciding && t.state === "conflict"));

  function shortcut(event: KeyboardEvent) {
    if (document.querySelector("dialog[open]")) return;
    const key = event.key.toLowerCase();
    const inTerminal = (event.target as Element).closest(".xterm");
    if (event.ctrlKey && !event.altKey && key === "tab" && store.tabs.length) {
      const at = store.tabs.indexOf(tab!) + (event.shiftKey ? -1 : 1);
      store.tab = store.tabs.at(at % store.tabs.length)!;
    } else if (mod(event) && key === "j" && tab) store.panel = !store.panel;
    else if (mod(event) && key === "b" && tab && (!inTerminal || MAC)) store.toggleComputer();
    // The shell needs Ctrl and Alt, but never Command.
    else if (mod(event) && key === ",") store.settings = true;
    else if (inTerminal && !event.metaKey) return;
    else if (mod(event) && event.shiftKey && key === "n" && tab) store.askNew(tab, true);
    else if (mod(event) && key === "t" && tab) void store.newTab(tab.server);
    else if (mod(event) && key === "w" && tab) store.closeTab(tab);
    // Alt+D is the other shortcut of Explorer. AltGr, which types letters, is Ctrl with Alt.
    else if (((mod(event) && !event.altKey && key === "l") || (!MAC && event.altKey && !event.ctrlKey && key === "d")) && tab) store.typing = store.online;
    else if (mod(event) && key === "f") document.getElementById("search")?.focus();
    else if ((MAC ? event.metaKey && key === "[" : event.altKey && key === "arrowleft") && tab) store.step(tab, -1);
    else if ((MAC ? event.metaKey && key === "]" : event.altKey && key === "arrowright") && tab) store.step(tab, 1);
    else if (key === "f5" || (mod(event) && key === "r")) {
      if (tab && store.online) void store.load(tab, true);
      if (tab && store.computerShown) void store.computer.load(true);
    } else return;
    event.preventDefault();
  }
</script>

<svelte:window onkeydown={shortcut} oncontextmenu={(e) => !(e.target as Element).closest("input, .xterm") && e.preventDefault()} />

{#snippet toast()}
  {#if store.toast}
    <div class="toast" role="status">
      <output>{store.toast.text}</output>
      {#each store.toast.actions as action (action.label)}<button onclick={() => { store.toast = null; action.run(); }}>{action.label}</button>{/each}
      <button onclick={() => (store.toast = null)}>Close</button>
    </div>
  {/if}
{/snippet}

<div class="app" style:--fill={store.color?.fill} style:--accent={store.color?.line} style:--tint={store.color?.tint}>
  <TitleBar />
  <NavBar />
  <div class="middle">
    <Sidebar />
    <main>
      {#if tab}
        {#if link?.state === "retrying" || link?.state === "off" || link?.state === "connecting"}
          <div class="lost" role="status">
            <Warning size={20} />
            <div>
              <strong>Connection to {store.name(tab.server)} lost</strong><br />
              <span>
                {#if link.state === "retrying"}Reconnecting, attempt {link.attempt} of 3.
                {:else if link.state === "connecting"}Connecting…
                {:else}{link.message ? `Could not connect: ${link.message}.` : "Could not connect."}{/if}
                {#if link.since}The list shows how it was at {link.since}.{/if}
              </span>
            </div>
            {#if link.state === "off"}<button class="primary" onclick={() => store.reconnect(tab.server)}>Reconnect</button>{/if}
          </div>
        {/if}
        <div class="files">
          {#if store.computerShown}<ComputerPane />{/if}
          <FileList pane={tab} />
          {#if tab.loading}<div class="loading" role="progressbar" aria-label="Reading the folder"></div>{/if}
          {@render toast()}
        </div>
      {:else if store.broken}
        <section class="start"><Warning size={48} /><h1>The settings could not be read</h1><p>{store.broken}</p></section>
      {:else if store.ready}
        <section class="start">
          <Logo size={132} />
          <h1>{store.servers.size ? "No open connection" : "Add your first server"}</h1>
          <p>{store.servers.size ? "Pick a server from the list on the left, or add a new one." : "Enter its address and user name. Your files and terminal open here."}</p>
          <button class="primary" onclick={() => (store.dialog = { server: null })}>Add server</button>
        </section>
      {/if}
      {#if !tab}{@render toast()}{/if}
      <BottomPanel />
    </main>
  </div>
  <footer>
    <button class="settings" onclick={() => (store.settings = true)} aria-label="Settings" title={keys("Settings (Ctrl+,)")}><Icon name="settings" /></button>
    {#if tab}<span>{items(tab.rows.length)}</span>{/if}<span>{picked}</span>
    {#if store.update.kind === "ready"}<button class="update" onclick={() => store.restartToUpdate()} title="Version {store.update.version} is ready">Restart to update</button>{/if}
    <button class="transfers" onclick={() => { store.view = "transfers"; store.panel = true; }}>{store.active ? `${items(store.active, "transfer")} running` : "No transfers running"}</button>
    {#if tab}<span>{!store.online ? "Not connected" : store.isS3(tab.server) ? "S3" : "SFTP"}</span>{/if}
  </footer>
</div>

{#if drag.ghost}<div class="ghost" style:transform="translate({drag.ghost.x}px, {drag.ghost.y}px)">{drag.ghost.text}</div>{/if}
{#if store.dialog}<ServerDialog {...store.dialog} />{/if}
{#if store.grouping}<GroupDialog {...store.grouping} />{/if}
{#if store.settings}<SettingsDialog />{/if}
{#if store.naming}<NameDialog {...store.naming} />{/if}
{#if store.permitting}<PermissionsDialog {...store.permitting} />{/if}
{#if store.replacing}<ReplaceDialog {...store.replacing} />{/if}
{#if store.removing}<RemoveDialog {...store.removing} />{/if}
{#if store.questions[0]}{#key store.questions[0].question}<HostKeyDialog question={store.questions[0]} />{/key}
{:else if store.changedKey}<HostKeyDialog />{/if}
{#if store.logins[0]}{#key store.logins[0].question}<LoginDialog asked={store.logins[0]} />{/key}{/if}
{#if deciding}<ConflictDialog transfer={deciding} />{/if}
{#if store.closing !== null}<CloseDialog count={store.closing} />{/if}

<style>
  .app { height: 100%; display: flex; flex-direction: column; }
  .middle { flex: 1; min-height: 0; display: flex; }
  main { position: relative; flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .files { position: relative; flex: 1; min-height: 0; display: flex; }
  .lost { display: flex; align-items: center; gap: 12px; flex: none; padding: 10px 14px 10px 18px; background: var(--warn-bg); }
  .lost div { flex: 1; min-width: 0; }
  .lost strong { font-weight: 600; }
  .lost span { color: var(--text); }
  /* The line appears with a delay so that it does not flash on short reads. */
  .loading { position: absolute; left: 0; right: 0; top: 0; height: 2px; background: var(--text); opacity: 0; animation: appear 0.1s 0.25s forwards; }
  @keyframes appear { to { opacity: 0.8; } }
  .start { flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 0 24px 40px; text-align: center; }
  h1 { margin: 18px 0 8px; font-size: 26px; line-height: 1.2; font-weight: 600; }
  .start p { margin: 0 0 22px; max-width: 420px; font-size: 15px; color: var(--text); text-wrap: balance; overflow-wrap: anywhere; user-select: text; }
  .toast { position: absolute; z-index: 4; left: 50%; bottom: 14px; transform: translateX(-50%); display: flex; align-items: center; gap: 6px; max-width: calc(100% - 32px); min-height: 42px; padding: 6px 6px 6px 16px; border-radius: 8px; background: var(--ink); color: var(--bg); box-shadow: 0 8px 24px var(--shadow); }
  .toast output { margin-right: 10px; overflow-wrap: anywhere; }
  .toast button { height: 30px; flex: none; padding: 0 11px; border-radius: 5px; background: color-mix(in srgb, var(--ink) 86%, var(--bg)); font-weight: 600; }
  .ghost {
    position: fixed; z-index: 5; top: 0; left: 0; max-width: 320px; padding: 8px 14px; border-radius: 7px;
    overflow: hidden; text-overflow: ellipsis; white-space: nowrap; pointer-events: none; font-weight: 600;
    background: var(--ink); color: var(--bg); box-shadow: 0 8px 24px var(--shadow);
  }
  footer { display: flex; align-items: center; gap: 18px; height: 28px; flex: none; padding: 0 14px; border-top: 1px solid var(--line); font-size: 12px; color: var(--soft); }
  footer button { height: 28px; }
  footer .settings { width: 28px; margin: 0 -8px 0 -8px; display: grid; place-items: center; border-radius: 5px; }
  footer .settings:hover, footer .update:hover { color: var(--ink); }
  footer .update { margin-left: auto; font-weight: 600; }
  footer .transfers { margin-left: auto; }
  footer .update + .transfers { margin-left: 0; }
</style>
