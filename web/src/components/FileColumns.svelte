<script lang="ts">
  import type { ServerFile } from '../data/server';
  import FileIcon from './FileIcon.svelte';

  /** Without a file this is the header row. */
  let { file, gap = 10 }: { file?: ServerFile; gap?: number } = $props();
</script>

<div class="columns" class:header={!file}>
  {#if file}
    <span class="name" style:gap="{gap}px"><FileIcon folder={file.folder} />{file.name}</span>
    <span class="detail">{file.modified}</span>
    <span class="size">{file.size}</span>
    <span class="detail">{file.owner}</span>
    <span class="detail">{file.permissions}</span>
  {:else}
    <span>Name ↑</span>
    <span class="detail">Modified</span>
    <span class="size">Size</span>
    <span class="detail">Owner</span>
    <span class="detail">Permissions</span>
  {/if}
</div>

<style>
  .columns {
    display: grid;
    grid-template-columns: 2.3fr 1.35fr 0.8fr 1.35fr 0.95fr;
    gap: 0 14px;
    align-items: center;
    height: 100%;
    color: var(--muted);
    white-space: nowrap;
  }

  .columns > span {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .header {
    color: #b3b5bd;
  }

  .name {
    display: flex;
    align-items: center;
    color: var(--white);
  }

  .size {
    text-align: right;
  }

  @media (max-width: 900px) {
    .columns {
      grid-template-columns: minmax(0, 1fr) auto;
    }

    .columns > .detail {
      display: none;
    }
  }
</style>
