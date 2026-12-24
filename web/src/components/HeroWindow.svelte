<script lang="ts">
  import { onMount } from 'svelte';
  import { siteFiles } from '../data/server';
  import { playInView, Timeline } from '../lib/motion';
  import FileColumns from './FileColumns.svelte';
  import FileIcon from './FileIcon.svelte';

  type Step = 'waiting' | 'grabbed' | 'dragging' | 'dropped' | 'uploading' | 'done';

  const uploadedFile = 'hero.webp';
  const files = siteFiles.slice(0, 8);

  let step = $state<Step>('done');
  let cursor = $state({ x: 0, y: 0, duration: 0, visible: false });
  let stage: HTMLElement;
  let source: HTMLElement;
  let list: HTMLElement;

  const holding = $derived(step === 'grabbed' || step === 'dragging');
  const uploaded = $derived(step === 'done');
  const transferVisible = $derived(step === 'uploading' || step === 'done');

  /** Position inside the stage. Offsets ignore the 3D tilt, unlike getBoundingClientRect. */
  function moveCursor(target: HTMLElement, shareX: number, shareY: number, duration: number) {
    let x = target.offsetWidth * shareX;
    let y = target.offsetHeight * shareY;
    for (
      let node: HTMLElement | null = target;
      node && node !== stage;
      node = node.offsetParent as HTMLElement | null
    ) {
      x += node.offsetLeft;
      y += node.offsetTop;
    }
    cursor = { x, y, duration, visible: true };
  }

  onMount(() => {
    const timeline = new Timeline();

    function play() {
      timeline.clear();
      timeline.after(500, () => {
        step = 'waiting';
        moveCursor(source, 0.95, 2.6, 0);
      });
      timeline.after(1000, () => moveCursor(source, 0.42, 0.5, 0.8));
      timeline.after(1950, () => (step = 'grabbed'));
      timeline.after(2300, () => {
        step = 'dragging';
        moveCursor(list, 0.36, 0.62, 1.3);
      });
      timeline.after(3750, () => (step = 'dropped'));
      timeline.after(4000, () => (step = 'uploading'));
      timeline.after(5700, () => {
        step = 'done';
        moveCursor(list, 0.62, 0.9, 1);
      });
      timeline.after(9800, play);
    }

    return playInView(stage, play, () => {
      timeline.clear();
      step = 'done';
    });
  });
</script>

<div class="stage" bind:this={stage}>
  <div class="desktop">
    <div class="title">Desktop</div>
    <div class="items">
      <div class="item"><FileIcon folder />site-design</div>
      <div class="item"><FileIcon onLight />app.css</div>
      <div
        class="item"
        class:selected={holding}
        class:lifted={step === 'dragging'}
        bind:this={source}
      >
        <FileIcon onLight />{uploadedFile}
      </div>
      <div class="item"><FileIcon onLight />notes.txt</div>
    </div>
  </div>

  <div class="app">
    <div class="tabs">
      <div class="tab active"><i></i><b>web-01</b>site</div>
      <div class="tab wide-only"><i></i><b>staging</b>site</div>
    </div>
    <div class="toolbar">
      <svg
        class="wide-only"
        width="58"
        height="18"
        viewBox="0 0 58 18"
        fill="none"
        stroke="#f1f1f3"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path d="M15 9H3.500M8 4.500L3.500 9 8 13.500" />
        <path d="M43 9h11.500M49.500 4.500L54 9l-4.500 4.500" stroke="#858892" />
      </svg>
      <div class="address">
        <span class="badge">Production</span>
        <span class="wide-only">web-01</span><span class="wide-only separator">›</span>
        <span>var</span><span class="separator">›</span>
        <span>www</span><span class="separator">›</span>
        <b>site</b>
      </div>
      <div class="search wide-only">Search this folder</div>
    </div>
    <div class="body">
      <div class="servers wide-only">
        <div class="group"><i style:background="var(--production-line)"></i>Production</div>
        <div class="server current">web-01</div>
        <div class="server">web-02</div>
        <div class="server">db-01</div>
        <div class="group"><i style:background="var(--test-line)"></i>Test</div>
        <div class="server">staging</div>
        <div class="server">test-db</div>
        <div class="group"><i style:background="var(--personal-line)"></i>Personal</div>
      </div>
      <div class="content">
        <div class="list" class:target={step === 'dragging'} bind:this={list}>
          <div class="row header"><FileColumns /></div>
          {#each files as file (file.name)}
            {@const isNew = file.name === uploadedFile}
            <div class="row" class:absent={isNew && !uploaded} class:fresh={isNew && uploaded}>
              <FileColumns {file} />
            </div>
          {/each}
        </div>
        <div class="transfers">
          <div class="panel-tabs"><span>Terminal</span><span class="current">Transfers</span></div>
          <div class="transfer" class:visible={transferVisible}>
            <span>{uploadedFile}</span>
            <span class="track">
              <span class="progress" class:full={transferVisible} class:done={uploaded}></span>
            </span>
            <span class="status">{uploaded ? 'Done' : 'Uploading'}</span>
          </div>
        </div>
      </div>
    </div>
  </div>

  <div
    class="cursor"
    class:visible={cursor.visible}
    style:transform="translate({cursor.x}px, {cursor.y}px)"
    style:--duration="{cursor.duration}s"
    aria-hidden="true"
  >
    <div class="ghost" class:visible={holding}><FileIcon onLight />{uploadedFile}</div>
    <svg width="22" height="27" viewBox="0 0 18 22">
      <path
        d="M2 1.500v16l4.200-3.800 2.700 6.300 2.900-1.200-2.700-6.200h5.700z"
        fill="#fff"
        stroke="#000"
        stroke-width="1.3"
        stroke-linejoin="round"
      />
    </svg>
  </div>
</div>

<style>
  .stage {
    position: relative;
    display: grid;
    grid-template-columns: 270px minmax(0, 1fr);
    gap: 26px;
    align-items: end;
    font-size: 14px;
  }

  .desktop {
    border-radius: 10px;
    background: var(--white);
    color: var(--panel);
    overflow: hidden;
  }

  .title {
    padding: 0 14px;
    background: #dcdde2;
    font-weight: 600;
    line-height: 40px;
  }

  .items {
    padding: 8px;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    padding: 0 10px;
    border-radius: 6px;
  }

  .selected {
    background: #c9cbd3;
  }

  .lifted {
    opacity: 0.45;
  }

  .app {
    border-radius: 12px;
    background: var(--panel);
    box-shadow:
      0 0 0 1px #4a4c55,
      0 50px 90px rgb(0 0 0 / 0.65);
    line-height: 1.4;
    overflow: hidden;
  }

  i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
  }

  .tabs {
    display: flex;
    align-items: flex-end;
    gap: 4px;
    height: 44px;
    padding: 0 10px;
    border-bottom: 2px solid var(--production);
    background: var(--panel-deep);
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 16px 0 12px;
    border-radius: 8px 8px 0 0;
    color: #c3c5cc;
    white-space: nowrap;
  }

  .tab i {
    background: var(--test-line);
  }

  .tab.active {
    background: var(--production);
    color: #fff;
  }

  .tab.active i {
    background: #fff;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    background: var(--panel-raised);
  }

  .toolbar svg {
    flex: none;
  }

  .address {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 36px;
    padding: 0 6px;
    border-radius: 6px;
    background: var(--production-tint);
    white-space: nowrap;
    overflow: hidden;
  }

  .separator {
    color: #c3c5cc;
  }

  .search {
    width: 170px;
    padding: 0 12px;
    border-radius: 6px;
    background: #383a41;
    color: var(--muted);
    line-height: 36px;
  }

  .body {
    display: flex;
  }

  .servers {
    flex: none;
    width: 172px;
    padding: 12px 10px;
    border-right: 1px solid var(--line);
    line-height: 30px;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 600;
  }

  .server + .group {
    margin-top: 8px;
  }

  .server {
    padding-left: 18px;
    border-radius: 5px;
    color: #c3c5cc;
  }

  .server.current {
    background: var(--production-tint);
    color: #fff;
  }

  .content {
    flex: 1;
    min-width: 0;
  }

  .list {
    height: 326px;
    padding: 0 8px 8px;
    box-shadow: inset 0 0 0 0 var(--production-line);
    transition: box-shadow 0.2s;
    overflow: hidden;
  }

  .list.target {
    box-shadow: inset 0 0 0 2px var(--production-line);
  }

  .row {
    height: 34px;
    padding: 0 10px;
    border-radius: 5px;
    transition:
      height 0.45s cubic-bezier(0.2, 0.8, 0.2, 1),
      opacity 0.3s 0.15s,
      background 0.9s;
    overflow: hidden;
  }

  .row.header {
    border-bottom: 1px solid var(--line);
    border-radius: 0;
  }

  .row.absent {
    height: 0;
    opacity: 0;
  }

  .row.fresh {
    background: #4a3a1a;
  }

  .transfers {
    padding: 0 18px 14px;
    border-top: 1px solid var(--line);
    background: var(--panel-deep);
  }

  .panel-tabs {
    display: flex;
    gap: 20px;
    color: #b3b5bd;
    line-height: 38px;
  }

  .panel-tabs .current {
    box-shadow: inset 0 -2px 0 var(--production-line);
    color: var(--white);
  }

  .transfer {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) auto;
    gap: 18px;
    align-items: center;
    height: 42px;
    opacity: 0;
    transition: opacity 0.25s;
  }

  .transfer.visible {
    opacity: 1;
  }

  .track {
    height: 6px;
    border-radius: 3px;
    background: #383a41;
    overflow: hidden;
  }

  .progress {
    display: block;
    width: 0;
    height: 100%;
    background: var(--yellow);
  }

  .progress.full {
    width: 100%;
    transition:
      width 1.6s linear,
      background 0.3s;
  }

  .progress.done {
    background: #5fcf8b;
  }

  .status {
    min-width: 92px;
    color: #c3c5cc;
  }

  .cursor {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 3;
    opacity: 0;
    transition:
      transform var(--duration) cubic-bezier(0.45, 0.05, 0.15, 1),
      opacity 0.3s;
    pointer-events: none;
  }

  .cursor.visible {
    opacity: 1;
  }

  .cursor svg {
    position: absolute;
    top: -2px;
    left: -2px;
  }

  .ghost {
    position: absolute;
    top: 14px;
    left: 12px;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 40px;
    padding: 0 18px 0 12px;
    border-radius: 7px;
    background: var(--yellow);
    color: var(--ink);
    font-size: 15px;
    font-weight: 600;
    white-space: nowrap;
    opacity: 0;
    transform: scale(0.6);
    transform-origin: 0 0;
    transition:
      opacity 0.18s,
      transform 0.25s cubic-bezier(0.2, 1.4, 0.4, 1);
  }

  .ghost.visible {
    opacity: 1;
    transform: none;
  }

  @media (max-width: 900px) {
    .stage {
      grid-template-columns: minmax(0, 1fr);
    }

    .desktop {
      order: 2;
      margin-right: 70px;
    }
  }
</style>
