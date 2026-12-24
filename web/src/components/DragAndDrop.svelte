<script lang="ts">
  import { onMount } from 'svelte';
  import { drawInView, isNarrow, prefersReducedMotion, Timeline } from '../lib/motion';
  import { PaperCanvas } from '../lib/papers/canvas';
  import { Burst, exchange } from '../lib/papers/scenes';
  import FileIcon from './FileIcon.svelte';

  type Panel = 'computer' | 'server';
  type Place = Panel | 'assets';
  type Files = Record<Place, string[]>;
  type Rule = 'upload' | 'download' | 'move';

  interface Transfer {
    name: string;
    from: Panel;
    to: Place;
  }

  interface Drag {
    name: string;
    from: Panel;
    over: Place | null;
    x: number;
    y: number;
  }

  let files = $state<Files>({
    computer: ['app.css', 'hero.webp', 'notes.txt'],
    server: ['deploy.sh', 'index.html', 'nginx.conf'],
    assets: [],
  });
  let message = $state('You can also select a file and press Enter.');
  let conflict = $state<Transfer | null>(null);
  let beforeMove = $state<Files | null>(null);
  let drag = $state<Drag | null>(null);
  let arrived = $state<{ name: string; place: Place; note: string } | null>(null);
  let tried = $state<Record<Rule, boolean>>({ upload: false, download: false, move: false });

  let section: HTMLElement;
  let canvas: HTMLCanvasElement;
  let demo: HTMLElement;
  let computerPanel: HTMLElement;
  let serverPanel: HTMLElement;
  let assetsFolder: HTMLElement;

  const burst = new Burst();
  const timeline = new Timeline();
  let stopDragging = () => {};

  const placeNames: Record<Place, string> = {
    computer: 'your computer',
    server: 'the server',
    assets: 'assets',
  };
  const inPlace = (place: Place) => `${place === 'assets' ? 'in' : 'on'} ${placeNames[place]}`;

  /** Returns true when the file really arrived, and false when nothing moved. */
  function transfer({ name, from, to }: Transfer, overwrite = false) {
    const exists = files[to].includes(name);
    beforeMove = null;
    if (exists && !overwrite) {
      conflict = { name, from, to };
      return false;
    }

    conflict = null;
    const isMove = from === 'server' && to === 'assets';
    const next = { ...files };
    if (!exists) next[to] = [...files[to], name].sort();
    if (isMove) {
      next.server = files.server.filter((file) => file !== name);
      beforeMove = files;
    }
    files = next;

    tried[isMove ? 'move' : from === 'computer' ? 'upload' : 'download'] = true;
    message = exists
      ? `${name} was replaced ${inPlace(to)}.`
      : `${name} was ${isMove ? 'moved' : 'copied'} to ${placeNames[to]}.`;
    arrived = { name, place: to, note: exists ? 'Replaced' : 'Copied' };
    timeline.clear();
    timeline.after(900, () => (arrived = null));
    return true;
  }

  function overwrite() {
    if (conflict) transfer(conflict, true);
  }

  function cancel() {
    conflict = null;
    message = 'Canceled. The existing file wasn’t changed.';
  }

  function undoMove() {
    if (!beforeMove) return;
    files = beforeMove;
    beforeMove = null;
    message = 'Move undone.';
  }

  function placeAt(event: PointerEvent): Place | null {
    const contains = (element: HTMLElement) => {
      const box = element.getBoundingClientRect();
      return (
        event.clientX >= box.left &&
        event.clientX <= box.right &&
        event.clientY >= box.top &&
        event.clientY <= box.bottom
      );
    };
    if (contains(assetsFolder)) return 'assets';
    if (contains(serverPanel)) return 'server';
    return contains(computerPanel) ? 'computer' : null;
  }

  function startDragging(event: PointerEvent, name: string, from: Panel) {
    if (event.button !== 0) return;
    stopDragging();
    const start = { x: event.clientX, y: event.clientY };
    const listeners = new AbortController();
    const { signal } = listeners;

    stopDragging = () => {
      listeners.abort();
      drag = null;
    };

    // Selected text on the page would otherwise start the browser's own drag and cancel this one.
    addEventListener('dragstart', (native) => native.preventDefault(), { signal });
    addEventListener('pointercancel', () => stopDragging(), { signal });
    addEventListener(
      'pointermove',
      (move) => {
        const distance = Math.hypot(move.clientX - start.x, move.clientY - start.y);
        if (!drag && distance < 5) return;
        const box = demo.getBoundingClientRect();
        conflict = null;
        drag = {
          name,
          from,
          over: placeAt(move),
          x: move.clientX - box.left + 8,
          y: move.clientY - box.top + 6,
        };
      },
      { signal },
    );
    addEventListener(
      'pointerup',
      (drop) => {
        const moved = drag !== null;
        const to = placeAt(drop);
        stopDragging();
        if (!moved || !to || to === from) return;
        if (transfer({ name, from, to }) && !prefersReducedMotion()) {
          const box = canvas.getBoundingClientRect();
          burst.add(drop.clientX - box.left, drop.clientY - box.top);
        }
      },
      { signal },
    );
  }

  function sendWithKeyboard(event: KeyboardEvent, name: string, from: Panel) {
    if (event.key !== 'Enter') return;
    event.preventDefault();
    transfer({ name, from, to: from === 'computer' ? 'server' : 'computer' });
  }

  onMount(() => {
    const papers = new PaperCanvas({ main: canvas }, '0 0 0');

    const stopDrawing = drawInView(section, ({ time, delta, still }) => {
      const narrow = isNarrow();
      const origin = canvas.getBoundingClientRect();
      const boxOf = (element: HTMLElement) => {
        const { left, top, width, height } = element.getBoundingClientRect();
        return { left: left - origin.left, top: top - origin.top, width, height };
      };
      const traffic = still ? [] : exchange(time, boxOf(computerPanel), boxOf(serverPanel), narrow);
      papers.draw([...traffic, ...burst.step(time, delta)], narrow);
    });

    return () => {
      stopDrawing();
      stopDragging();
      timeline.clear();
    };
  });
</script>

{#snippet row(name: string, panel: Panel)}
  {@const isNew = arrived?.name === name && arrived.place === panel}
  <button
    class="row file"
    class:fresh={isNew}
    class:lifted={drag?.name === name && drag.from === panel}
    onpointerdown={(event) => startDragging(event, name, panel)}
    onkeydown={(event) => sendWithKeyboard(event, name, panel)}
  >
    <FileIcon onLight={panel === 'computer'} />
    <span>{name}</span>
    <span class="note">{isNew ? arrived?.note : ''}</span>
  </button>
{/snippet}

{#snippet rule(name: Rule, text: string, path: string)}
  <li class:tried={tried[name]}>
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
      aria-hidden="true"
    >
      <path d={path} />
    </svg>
    {text}
  </li>
{/snippet}

<section id="drag" bind:this={section}>
  <canvas bind:this={canvas} aria-hidden="true"></canvas>
  <div class="wrap">
    <h2>Drag files in and out</h2>
    <div class="intro">
      <p>
        This demo works. Pick up a file and drop it on the other side, or into the assets folder.
      </p>
      <ul>
        {@render rule('upload', 'Computer to server makes a copy', 'M2 8h12M9 3l5 5-5 5')}
        {@render rule('download', 'Server to computer makes a copy', 'M14 8H2M7 3L2 8l5 5')}
        {@render rule(
          'move',
          'Moving within the server can be undone',
          'M3 14V8a4 4 0 0 1 4-4h7M10.5 1L14 4l-3.5 3',
        )}
      </ul>
    </div>

    <div class="demo" bind:this={demo}>
      <div class="panels">
        <div
          class="panel computer"
          class:target={drag?.from === 'server' && drag.over === 'computer'}
          bind:this={computerPanel}
        >
          <div class="title">My computer</div>
          {#each files.computer as name (name)}
            {@render row(name, 'computer')}
          {/each}
        </div>
        <div
          class="panel server"
          class:target={drag?.from === 'computer' && drag.over === 'server'}
          bind:this={serverPanel}
        >
          <div class="title"><span class="badge">Production</span>web-01 › site</div>
          <div class="row folder" class:target={drag?.over === 'assets'} bind:this={assetsFolder}>
            <FileIcon folder />
            <span>assets</span>
            <span class="note">
              {#if drag?.over === 'assets'}
                {drag.from === 'computer' ? 'Upload here' : 'Move here'}
              {/if}
            </span>
          </div>
          {#each files.server as name (name)}
            {@render row(name, 'server')}
          {/each}
        </div>
      </div>

      <div class="result">
        {#if conflict}
          <div class="question">
            <output>“{conflict.name}” already exists {inPlace(conflict.to)}.</output>
            <div class="answers">
              <button onclick={overwrite}>Overwrite</button>
              <button onclick={cancel}>Cancel</button>
            </div>
          </div>
        {:else}
          <output>{message}</output>
          {#if beforeMove}<button class="undo" onclick={undoMove}>Undo</button>{/if}
        {/if}
      </div>

      {#if drag}
        <div class="ghost" style:transform="translate({drag.x}px, {drag.y}px)" aria-hidden="true">
          <FileIcon onLight />{drag.name}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  section {
    padding: 130px 0 120px;
    background: #17120a;
    overflow: hidden;
  }

  canvas {
    position: absolute;
    inset: 0;
    z-index: 2;
    width: 100%;
    height: 100%;
    pointer-events: none;
  }

  h2 {
    margin-bottom: 52px;
  }

  .intro {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 26px 60px;
    margin-bottom: 60px;
  }

  p {
    max-width: 440px;
    color: #ddd6c4;
  }

  ul {
    display: grid;
    gap: 16px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 14px;
    transition: color 0.3s;
  }

  li svg {
    flex: none;
    transform: translateY(2px);
  }

  li.tried {
    color: var(--yellow);
  }

  .demo {
    position: relative;
    font-size: 15px;
    user-select: none;
  }

  .panels {
    display: grid;
    grid-template-columns: minmax(0, 4fr) minmax(0, 5fr);
    gap: 200px;
  }

  .panel {
    min-height: 330px;
    padding: 0 10px 14px;
    border-radius: 12px;
    transition: box-shadow 0.15s;
  }

  .computer {
    background: var(--white);
    color: var(--panel);
  }

  .server {
    background: var(--panel);
    box-shadow: 0 0 0 1px var(--line);
  }

  .panel.target {
    box-shadow: 0 0 0 3px var(--yellow);
  }

  .title {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 10px;
    font-weight: 600;
  }

  .badge {
    font-size: 14px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    height: 46px;
    padding: 0 10px;
    border-radius: 7px;
    transition: background 0.5s;
  }

  .file {
    touch-action: none;
    cursor: grab;
  }

  .fresh {
    background: rgb(255 214 104 / 0.4);
  }

  .lifted {
    opacity: 0.35;
  }

  .folder {
    transition-duration: 0.15s;
  }

  .folder.target {
    background: var(--production-tint);
  }

  .note {
    margin-left: auto;
    color: var(--muted);
    font-size: 14px;
  }

  .computer .note {
    color: #55575f;
  }

  .folder .note {
    color: var(--production-line);
    font-weight: 600;
  }

  .result {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 60px;
    margin-top: 16px;
    color: var(--text);
  }

  .question {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 22px;
    padding: 8px 8px 8px 18px;
    border-radius: 10px;
    background: var(--white);
    color: var(--panel);
  }

  .answers {
    display: flex;
    gap: 8px;
  }

  .answers button,
  .undo {
    height: 44px;
    padding: 0 16px;
    border-radius: 7px;
    background: #d3d4da;
    color: var(--panel);
    font-weight: 600;
  }

  .undo {
    background: var(--white);
  }

  .ghost {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 42px;
    padding: 0 18px 0 13px;
    border-radius: 7px;
    background: var(--yellow);
    color: var(--ink);
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
  }

  @media (max-width: 900px) {
    .panels {
      grid-template-columns: minmax(0, 1fr);
      gap: 120px;
    }

    .panel {
      min-height: 0;
    }
  }
</style>
