<script lang="ts">
  import type { DemoApp } from './app.svelte';
  import Icon from './Icon.svelte';

  let { app, simple = false }: { app: DemoApp; simple?: boolean } = $props();
  const tab = $derived(app.tab);
  const s3 = $derived(tab.server.kind === 's3');
  const crumbs = $derived([
    { name: tab.server.name, path: [] as string[] },
    ...tab.path.map((name, i) => ({ name, path: tab.path.slice(0, i + 1) })),
  ]);

  function togglePanel() {
    app.panel = app.panel ? null : s3 ? 'transfers' : 'terminal';
  }
</script>

<div class="bar">
  <button class="flat tool" aria-label="Back" disabled={!tab.at} onclick={() => app.step(-1)}>
    <Icon name="back" />
  </button>
  <button
    class="flat tool"
    aria-label="Forward"
    disabled={tab.at >= tab.history.length - 1}
    onclick={() => app.step(1)}
  >
    <Icon name="forward" />
  </button>
  <div class="path">
    <span class="group">{app.group.name}</span>
    {#each crumbs as { name, path }, i (i)}
      {#if i}<Icon name="chevron" size={12} />{/if}
      <button class={{ here: i === crumbs.length - 1 }} onclick={() => app.go(path)}>{name}</button>
    {/each}
  </div>
  {#if !simple}
    <label class="search">
      <Icon name="search" size={14} />
      <input
        aria-label="Search this folder"
        placeholder="Search this folder"
        bind:value={app.query}
      />
    </label>
    <button
      class={['flat panel', { on: app.computerShown }]}
      aria-pressed={app.computerShown}
      aria-label="My computer"
      data-tour="computer"
      onclick={() => (app.computerShown = !app.computerShown)}
    >
      <Icon name="computer" /><span>My computer</span>
    </button>
    <button
      class={['flat panel', { on: app.panel }]}
      aria-pressed={!!app.panel}
      aria-label={s3 ? 'Transfers' : 'Terminal'}
      onclick={togglePanel}
    >
      <Icon name={s3 ? 'transfers' : 'terminal'} /><span>{s3 ? 'Transfers' : 'Terminal'}</span>
    </button>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: none;
    height: 50px;
    padding: 0 10px;
    background: var(--bar);
  }
  .tool {
    display: grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    border-radius: 6px;
  }
  .path {
    display: flex;
    align-items: center;
    gap: 2px;
    flex: 1;
    min-width: 0;
    height: 34px;
    margin-left: 6px;
    padding: 0 5px;
    overflow: hidden;
    white-space: nowrap;
    border-radius: 6px;
    background: var(--tint);
    transition: background-color 0.3s;
  }
  .group {
    flex: none;
    height: 24px;
    margin-right: 4px;
    padding: 0 9px;
    border-radius: 4px;
    background: var(--fill);
    color: #fff;
    font-weight: 600;
    line-height: 24px;
    transition: background-color 0.3s;
  }
  .path button {
    flex: none;
    height: 26px;
    padding: 0 7px;
    border-radius: 4px;
  }
  .path button:hover {
    background: var(--shade);
  }
  .path .here {
    font-weight: 600;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 1 210px;
    min-width: 120px;
    height: 34px;
    margin-left: 6px;
    padding: 0 10px;
    border-radius: 6px;
    background: var(--field);
    color: var(--mute);
  }
  .search input:not([type='checkbox']) {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: none;
  }
  .search input:focus-visible {
    outline: 0;
  }
  .search:focus-within {
    box-shadow: inset 0 0 0 1px var(--edge);
  }
  .panel {
    display: flex;
    align-items: center;
    gap: 7px;
    flex: none;
    height: 34px;
    margin-left: 6px;
    padding: 0 11px;
    border-radius: 6px;
  }
  .on {
    background: var(--hover);
  }
  @container (max-width: 860px) {
    .panel span,
    .search {
      display: none;
    }
  }
  @container (max-width: 520px) {
    .tool {
      display: none;
    }
    .path {
      margin-left: 0;
    }
    .panel {
      margin-left: 2px;
    }
  }
</style>
