<script lang="ts">
  import type { DemoApp, Side } from './app.svelte';
  import FileIcon from './FileIcon.svelte';
  import { isFolder, size, type Item } from './files';
  import Icon from './Icon.svelte';

  interface Props {
    app: DemoApp;
    side: Side;
    /** A file is being dragged over this list. */
    over?: boolean;
    /** The folder in this list that the file would go into. */
    overFolder?: string | null;
    onpress?: (event: PointerEvent, item: Item) => void;
  }

  let { app, side, over = false, overFolder = null, onpress }: Props = $props();
  const items = $derived(app.listed(side));
  const local = $derived(side === 'computer');
  const s3 = $derived(!local && app.tab.server.kind === 's3');

  const isSelected = (item: Item) => app.selected?.side === side && app.selected.name === item.name;

  /** A second tap or Enter opens; a mouse needs a double click. */
  function click(event: MouseEvent, item: Item) {
    const touch = event instanceof PointerEvent && event.pointerType === 'touch';
    if (isSelected(item) && (touch || event.detail === 0)) app.enter(side, item);
    else app.selected = { side, name: item.name };
  }
</script>

<div class={['pane', { local, s3, over: over && !overFolder }]} data-side={side}>
  {#if local}
    <div class="where">
      <button
        class="flat up"
        aria-label="Parent folder"
        disabled={!app.computerPath.length}
        onclick={() => (app.computerPath = app.computerPath.slice(0, -1))}
      >
        <Icon name="up" size={14} />
      </button>
      <span>My computer</span>
      {#each app.computerPath as name (name)}
        <Icon name="chevron" size={12} /><b>{name}</b>
      {/each}
    </div>
  {/if}
  <div class="head" aria-hidden="true">
    <span>Name ↑</span>
    {#if !local}<span class="modified">Modified</span>{/if}
    <span class="size">Size</span>
    {#if !local && !s3}<span class="owner">Owner</span><span class="mode">Permissions</span>{/if}
  </div>
  <div class="list">
    {#each items as item (item.name)}
      <div class="line">
        <button
          class={['row', { selected: isSelected(item), target: overFolder === item.name }]}
          aria-pressed={isSelected(item)}
          data-folder={isFolder(item) ? item.name : undefined}
          data-tour="{side}-{item.name}"
          onclick={(event) => click(event, item)}
          ondblclick={() => app.enter(side, item)}
          onpointerdown={(event) => onpress?.(event, item)}
        >
          <span class="name"><FileIcon folder={isFolder(item)} />{item.name}</span>
          {#if !local}<span class="modified">{item.modified}</span>{/if}
          <span class="size">{isFolder(item) ? '' : size(item.size)}</span>
          {#if !local && !s3}
            <span class="owner">deploy:www-data</span><span class="mode">{item.mode}</span>
          {/if}
        </button>
        <!-- For touch screens and the keyboard, which cannot drag. -->
        {#if isSelected(item)}
          <button class="copy" onclick={() => app.copy(side, item)}>
            {local ? 'Upload' : 'Download'}
          </button>
        {/if}
      </div>
    {:else}
      <p>
        {app.query && !local
          ? `Nothing in this folder matches "${app.query}".`
          : 'This folder is empty.'}
      </p>
    {/each}
  </div>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
  }
  .pane.local {
    flex: 0 0 34%;
    border-right: 1px solid var(--line);
  }
  .where {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 34px;
    padding: 0 12px 0 8px;
    white-space: nowrap;
  }
  .where b {
    font-weight: 600;
  }
  .up {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 4px;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 118px 66px 112px 76px;
    gap: 14px;
    padding: 0 12px !important;
  }
  .s3 .head,
  .s3 .row {
    grid-template-columns: minmax(120px, 1fr) 118px 66px;
  }
  .local .head,
  .local .row {
    grid-template-columns: minmax(0, 1fr) 66px;
  }
  .head {
    flex: none;
    height: 32px;
    margin: 0 6px;
    border-bottom: 1px solid var(--line);
    color: var(--mute);
    line-height: 32px;
  }
  .size {
    text-align: right;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 2px 6px;
    overflow: hidden auto;
    overscroll-behavior: contain;
  }
  .over .list {
    box-shadow: inset 0 0 0 2px var(--accent);
  }
  .line {
    position: relative;
  }
  .row {
    width: 100%;
    height: 30px;
    border-radius: 5px;
    color: var(--soft) !important;
    line-height: 30px;
    text-align: left;
    user-select: none;
  }
  .row > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row .name {
    color: var(--ink);
  }
  .row .name :global(svg) {
    margin-right: 9px;
    vertical-align: -3px;
  }
  .row .size {
    text-align: right;
  }
  .row:hover {
    background: var(--shade);
  }
  .row.selected {
    background: var(--selected);
  }
  .row.target {
    background: var(--tint);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .copy {
    position: absolute;
    right: 4px;
    top: 3px;
    height: 24px;
    padding: 0 10px !important;
    border-radius: 4px;
    background: var(--ink) !important;
    color: var(--bg) !important;
    font-weight: 600 !important;
  }
  @media (hover: hover) {
    .copy:not(:focus-visible) {
      opacity: 0;
      pointer-events: none;
    }
  }
  p {
    margin: 48px 24px;
    text-align: center;
    color: var(--mute);
  }
  /* A narrow list drops the least needed columns, as in the app. */
  @container (max-width: 600px) {
    .pane:not(.local, .s3) .head,
    .pane:not(.local, .s3) .row {
      grid-template-columns: minmax(120px, 1fr) 118px 66px 76px;
    }
    .owner {
      display: none;
    }
  }
  @container (max-width: 470px) {
    .head,
    .row {
      grid-template-columns: minmax(0, 1fr) 66px !important;
    }
    .modified,
    .mode {
      display: none;
    }
  }
</style>
