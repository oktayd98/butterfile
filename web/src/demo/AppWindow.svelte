<script lang="ts">
  import type { DemoApp, Side } from './app.svelte';
  import ConflictDialog from './ConflictDialog.svelte';
  import FilePane from './FilePane.svelte';
  import FileWindow from './FileWindow.svelte';
  import { find, isFolder, type Item } from './files';
  import Icon from './Icon.svelte';
  import NavBar from './NavBar.svelte';
  import Sidebar from './Sidebar.svelte';
  import Terminal from './Terminal.svelte';
  import TitleBar from './TitleBar.svelte';
  import Transfers from './Transfers.svelte';
  import './demo.css';

  interface Props {
    app: DemoApp;
    typed?: string;
    element?: HTMLDivElement;
  }

  let { app, typed = $bindable(''), element = $bindable() }: Props = $props();
  const s3 = $derived(app.tab.server.kind === 's3');
  const view = $derived(s3 && app.panel ? 'transfers' : app.panel);
  const count = $derived(app.folder.items.length);

  // --- Dragging a file from one list to the other ---
  let press: { item: Item; from: Side; x: number; y: number } | null = null;
  let ghost = $state<{ name: string; x: number; y: number } | null>(null);
  let over = $state<{ side: Side; folder: string | null } | null>(null);

  const down = (from: Side) => (event: PointerEvent, item: Item) => {
    if (event.button || event.pointerType === 'touch') return;
    press = { item, from, x: event.clientX, y: event.clientY };
  };

  /** Also called by the tour, which has no real pointer. */
  export function dragTo(name: string, from: Side, x: number, y: number) {
    const box = element!.getBoundingClientRect();
    ghost = { name, x: x - box.left + 12, y: y - box.top + 8 };
    const under = document
      .elementsFromPoint(x, y)
      .find((el) => element!.contains(el) && !el.closest('.cursor'));
    const side = under?.closest<HTMLElement>('[data-side]')?.dataset.side as Side | undefined;
    const folder = under?.closest<HTMLElement>('[data-folder]')?.dataset.folder ?? null;
    over = side && side !== from ? { side, folder } : null;
  }

  export function drop(item: Item, from: Side) {
    if (over) {
      const into = over.folder
        ? find(over.side === 'server' ? app.tab.server.root : app.computer, [
            ...(over.side === 'server' ? app.tab.path : app.computerPath),
            over.folder,
          ])
        : null;
      app.copy(from, item, into ?? undefined);
    }
    ghost = over = null;
  }

  function move(event: PointerEvent) {
    if (!press) return;
    if (!ghost && Math.hypot(event.clientX - press.x, event.clientY - press.y) < 5) return;
    dragTo(press.item.name, press.from, event.clientX, event.clientY);
  }

  function up() {
    if (press && ghost) drop(press.item, press.from);
    press = null;
  }

  function cancel() {
    press = ghost = over = null;
  }
</script>

<svelte:window
  onpointermove={move}
  onpointerup={up}
  onpointercancel={cancel}
  onkeydown={(event) => event.key === 'Escape' && cancel()}
/>

<div class="app-ui app-window" bind:this={element}>
  <div class="inside" data-color={app.group.color}>
    <TitleBar {app} />
    <NavBar {app} />
    <div class="middle">
      <Sidebar {app} />
      <div class="main">
        <div class="lists">
          {#if app.computerShown}
            <FilePane
              {app}
              side="computer"
              onpress={down('computer')}
              over={over?.side === 'computer'}
            />
          {/if}
          <FilePane
            {app}
            side="server"
            onpress={down('server')}
            over={over?.side === 'server'}
            overFolder={over?.side === 'server' ? over.folder : null}
          />
        </div>
        {#if app.panel}
          <div class="bottom">
            <div class="views">
              {#if !s3}
                <button
                  class={{ on: view === 'terminal' }}
                  onclick={() => (app.panel = 'terminal')}
                >
                  Terminal
                </button>
              {/if}
              <button
                class={{ on: view === 'transfers' }}
                data-tour="transfers"
                onclick={() => (app.panel = 'transfers')}
              >
                Transfers{app.running ? ` (${app.running})` : ''}
              </button>
              <button
                class="flat close"
                aria-label="Close panel"
                onclick={() => (app.panel = null)}
              >
                <Icon name="close" size={14} />
              </button>
            </div>
            <div class="view">
              {#if view === 'terminal'}<Terminal {app} bind:typed />{:else}<Transfers {app} />{/if}
            </div>
          </div>
        {/if}
      </div>
    </div>
    <div class="status">
      <span>{count} {count === 1 ? 'item' : 'items'}</span>
      <span class="running">
        {app.running
          ? `${app.running} transfer${app.running === 1 ? '' : 's'} running`
          : 'No transfers running'}
      </span>
      <span>{s3 ? 'S3' : 'SFTP'}</span>
    </div>
  </div>

  {#if ghost}
    <div class="ghost" style:transform="translate({ghost.x}px, {ghost.y}px)">{ghost.name}</div>
  {/if}
  {#if app.asking?.conflict}
    {@const asking = app.asking}
    <div class="veil">
      <div class="modal">
        <ConflictDialog
          conflicts={[asking.conflict!]}
          onanswer={(decision) => app.answer(asking, decision === 'newer' ? 'overwrite' : decision)}
        />
      </div>
    </div>
  {/if}
  {#if app.opened}
    {@const { file, path } = app.opened}
    <div class="opened">
      {#key file}
        <FileWindow
          {file}
          {path}
          onsave={(text) => app.save(file, text)}
          onclose={() => (app.opened = null)}
        />
      {/key}
    </div>
  {/if}
</div>

<style>
  .app-window {
    position: relative;
    height: 100%;
    overflow: hidden;
    border-radius: 10px;
    container-type: inline-size;
  }
  .inside {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .middle,
  .lists {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .bottom {
    display: flex;
    flex-direction: column;
    flex: none;
    height: 34%;
    border-top: 1px solid var(--line);
    background: var(--panel);
  }
  .views {
    display: flex;
    align-items: center;
    gap: 18px;
    flex: none;
    height: 36px;
    padding: 0 10px 0 18px;
  }
  .views button:not(.close) {
    height: 36px;
    border-bottom: 2px solid transparent;
    color: var(--mute);
  }
  .views .on:not(.close) {
    border-color: var(--accent);
    color: var(--ink);
  }
  .close {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    margin-left: auto;
    border-radius: 5px;
  }
  .view {
    flex: 1;
    min-height: 0;
  }
  .status {
    display: flex;
    align-items: center;
    gap: 18px;
    flex: none;
    height: 28px;
    padding: 0 14px;
    border-top: 1px solid var(--line);
    color: var(--soft);
    font-size: 12px;
  }
  .running {
    margin-left: auto;
  }
  .ghost {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 4;
    padding: 8px 14px;
    border-radius: 7px;
    background: var(--ink);
    color: var(--bg);
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.4);
  }
  .veil {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: grid;
    place-items: center;
    padding: 12px;
    background: var(--veil);
  }
  .modal {
    width: min(560px, 100%);
    max-height: 100%;
    overflow-y: auto;
    border-radius: 10px;
    background: var(--bar);
    box-shadow:
      0 0 0 1px var(--line),
      0 24px 60px rgb(0 0 0 / 0.4);
  }
  .opened {
    position: absolute;
    z-index: 3;
    inset: 13% 6% 9% 34%;
    animation: open 0.18s ease-out;
  }
  @keyframes open {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
  @container (max-width: 520px) {
    .lists {
      flex-direction: column;
    }
    .lists > :global([data-side='computer']) {
      flex: 1;
      width: 100%;
      min-height: 0;
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
  }
  @container (max-width: 700px) {
    .opened {
      inset: 12% 3% 8%;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .opened {
      animation: none;
    }
  }
</style>
