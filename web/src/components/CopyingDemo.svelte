<script lang="ts">
  import { onDestroy } from 'svelte';
  import ConflictDialog, { type Conflict } from '../demo/ConflictDialog.svelte';
  import type { File } from '../demo/files';
  import '../demo/demo.css';

  const version = (name: string, size: number, modified: string): File => ({
    kind: 'file',
    name,
    size,
    modified,
    mode: 'rw-r--r--',
  });
  const conflicts: Conflict[] = [
    {
      added: version('index.html', 202, '2026-12-25 10:18'),
      there: version('index.html', 201, '2026-12-11 17:26'),
    },
    {
      added: version('main.css', 14_234, '2026-12-10 09:02'),
      there: version('main.css', 14_541, '2026-12-18 11:05'),
    },
  ];
  const results = {
    overwrite: '2 files uploaded',
    newer: '1 file uploaded, 1 skipped',
    skip: '2 files skipped',
  };

  let step = $state<'asking' | 'later' | 'running' | 'done'>('asking');
  let result = $state('');
  let progress = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;

  function answer(decision: keyof typeof results | 'later') {
    if (decision === 'later') {
      step = 'later';
      return;
    }
    result = results[decision];
    if (decision === 'skip') {
      progress = 100;
      step = 'done';
      return;
    }
    step = 'running';
    timer = setInterval(() => {
      progress = Math.min(100, progress + 4);
      if (progress < 100) return;
      clearInterval(timer);
      step = 'done';
    }, 50);
  }

  function restart() {
    progress = 0;
    step = 'asking';
  }

  onDestroy(() => clearInterval(timer));

  const note = $derived(
    {
      asking: '2 files already exist there',
      later: '2 files already exist there',
      running: 'Running',
      done: result,
    }[step],
  );
</script>

{#snippet row(name: string, percent: number, note: string, state = '')}
  <span class="name">{name}</span>
  <span class="track"><i class={state} style:width="{percent}%"></i></span>
  <span class="percent">{percent}%</span>
  <span class="note">{note}</span>
{/snippet}

<div class="app-ui window">
  <div class="question">
    <!-- It keeps its place when it's answered, so the rows below don't jump. -->
    <div class={{ hidden: step !== 'asking' }}>
      <ConflictDialog {conflicts} onanswer={answer} />
    </div>
    {#if step !== 'asking'}
      <p role="status">
        {step === 'later' ? 'The transfer waits for you in the list below.' : note}
      </p>
    {/if}
  </div>
  <div class="rows">
    <div class="row">
      {@render row('site', progress, note, step === 'done' ? 'done' : '')}
      {#if step === 'done'}
        <button class="secondary" onclick={restart}>Again</button>
      {:else}
        <button class="secondary" disabled={step === 'running'} onclick={() => (step = 'asking')}>
          Choose…
        </button>
      {/if}
    </div>
    <div class="row">{@render row('catalog-2027.pdf', 64, 'Running')}</div>
    <div class="row">{@render row('photos', 100, '12 files downloaded', 'done')}</div>
  </div>
</div>

<style>
  .window {
    overflow: hidden;
    border-radius: 10px;
    background: var(--bar);
    box-shadow: 0 0 0 1px var(--line);
    container-type: inline-size;
  }
  .question {
    display: grid;
  }
  .question > * {
    grid-area: 1 / 1;
    min-width: 0;
  }
  .hidden {
    visibility: hidden;
  }
  p {
    place-self: center;
    padding: 24px;
    color: var(--text);
    font-size: 14px;
    text-align: center;
  }
  .rows {
    background: var(--panel);
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 130px 36px minmax(0, 1.25fr) 78px;
    align-items: center;
    gap: 14px;
    height: 40px;
    padding: 0 18px;
    border-top: 1px solid var(--line);
    white-space: nowrap;
  }
  .name,
  .note {
    overflow: hidden;
    text-overflow: ellipsis;
  }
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
  .percent {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .row button {
    min-height: 28px;
    padding: 0 !important;
    border-radius: 4px;
  }
  @container (max-width: 560px) {
    .row {
      grid-template-columns: minmax(0, 1fr) 60px 36px 74px;
      gap: 10px;
      padding: 0 14px;
    }
    .note {
      display: none;
    }
  }
</style>
