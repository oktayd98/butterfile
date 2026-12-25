<script lang="ts">
  import type { DemoApp, Transfer } from './app.svelte';

  let { app }: { app: DemoApp } = $props();

  function note({ state, way }: Transfer): string {
    if (state === 'done') return way.startsWith('My computer') ? 'Uploaded' : 'Downloaded';
    if (state === 'waiting') return '1 file already exists there';
    if (state === 'skipped') return '1 file skipped';
    return state[0].toUpperCase() + state.slice(1);
  }
</script>

<div class="all">
  {#each app.transfers as transfer (transfer.id)}
    {@const percent = transfer.state === 'skipped' ? 100 : Math.floor(transfer.progress)}
    <div class="row">
      <span class="name">{transfer.name}</span>
      <span class="way">{transfer.way}</span>
      <span class="track"><i class={transfer.state} style:width="{percent}%"></i></span>
      <span class="percent">{percent}%</span>
      <span class="note">{note(transfer)}</span>
      <span class="buttons">
        {#if transfer.state === 'waiting'}
          <button class="secondary" onclick={() => (app.asking = transfer)}>Choose…</button>
        {:else if transfer.state === 'running' || transfer.state === 'paused'}
          <button class="secondary" onclick={() => app.togglePause(transfer)}>
            {transfer.state === 'paused' ? 'Resume' : 'Pause'}
          </button>
          <button class="secondary" onclick={() => (transfer.state = 'cancelled')}>Cancel</button>
        {:else}
          <button class="secondary" onclick={() => app.remove(transfer)}>Remove</button>
        {/if}
      </span>
    </div>
  {:else}
    <p>No transfers yet. Drag a file from one list to the other.</p>
  {/each}
</div>

<style>
  .all {
    height: 100%;
    padding: 0 8px 0 18px;
    overflow-y: auto;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(90px, 1fr) minmax(120px, 1.3fr) minmax(60px, 1fr) 40px minmax(
        90px,
        1.1fr
      ) auto;
    align-items: center;
    gap: 14px;
    height: 38px;
    border-bottom: 1px solid var(--line);
  }
  .row > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .way,
  .note {
    color: var(--soft);
  }
  .track {
    height: 4px;
    border-radius: 2px;
    background: var(--field);
  }
  .track i {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--ink);
  }
  .track .done {
    background: var(--good);
  }
  .track .skipped,
  .track .cancelled {
    background: var(--dim);
  }
  .percent {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .buttons button {
    min-height: 26px;
    padding: 0 10px !important;
    border-radius: 4px;
  }
  p {
    margin: 12px 0;
    color: var(--mute);
  }
  @container (max-width: 760px) {
    .row {
      grid-template-columns: minmax(0, 1fr) 60px 36px auto;
      gap: 10px;
    }
    .way,
    .note {
      display: none;
    }
  }
</style>
