<script lang="ts">
  import type { DemoApp } from './app.svelte';
  import Icon from './Icon.svelte';

  let { app }: { app: DemoApp } = $props();
</script>

<!-- macOS draws its window buttons on the left, Windows on the right. -->
<div class="titles">
  <span class="mac" aria-hidden="true"><i></i><i></i><i></i></span>
  <div class="tabs" role="group" aria-label="Tabs">
    {#each app.tabs as tab, i (tab.server.id)}
      <div
        class={['tab', { active: i === app.current }]}
        data-color={app.groupOf(tab.server).color}
        data-tour="tab-{tab.server.id}"
      >
        <button
          class="pick"
          aria-current={i === app.current}
          onclick={() => {
            app.current = i;
            app.selected = null;
          }}
        >
          <span class="mark"></span>
          <strong>{tab.server.name}</strong>
          <span class="folder">{tab.path.at(-1) ?? '/'}</span>
        </button>
        {#if app.tabs.length > 1}
          <button class="close" aria-label="Close {tab.server.name}" onclick={() => app.close(i)}>
            <Icon name="close" size={14} />
          </button>
        {/if}
      </div>
    {/each}
  </div>
  <span class="windows" aria-hidden="true">
    <Icon name="minimize" size={14} /><Icon name="maximize" size={14} /><Icon name="close" />
  </span>
</div>

<style>
  .titles {
    display: flex;
    align-items: flex-end;
    flex: none;
    height: 42px;
    padding-left: 8px;
    background: var(--deep);
    border-bottom: 2px solid var(--fill);
    transition: border-color 0.3s;
  }
  .tabs {
    display: flex;
    gap: 4px;
    min-width: 0;
  }
  .tab {
    display: flex;
    align-items: center;
    flex: 0 1 188px;
    width: 188px;
    min-width: 60px;
    height: 34px;
    border-radius: 8px 8px 0 0;
    color: var(--text);
  }
  .tab:hover {
    background: var(--bar);
  }
  .tab.active {
    background: var(--fill);
    color: #fff;
    transition: background-color 0.3s;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: 1;
    min-width: 0;
    height: 100%;
    padding-left: 12px !important;
    overflow: hidden;
    white-space: nowrap;
  }
  strong {
    font-weight: 600;
  }
  .folder {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mark {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: var(--accent);
  }
  .active .mark {
    background: #fff;
  }
  .close {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    margin-right: 5px;
    border-radius: 5px;
  }
  .close:hover {
    background: rgb(255 255 255 / 0.15);
  }
  .windows {
    display: flex;
    align-items: center;
    gap: 30px;
    height: 100%;
    margin-left: auto;
    padding: 0 16px;
    color: var(--text);
  }
  .mac {
    display: none;
    align-self: center;
    gap: 8px;
    padding: 0 16px 0 6px;
  }
  .mac i {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #ff5f57;
  }
  .mac i:nth-child(2) {
    background: #febc2e;
  }
  .mac i:nth-child(3) {
    background: #28c840;
  }
  :global(html[data-system='mac']) .mac {
    display: flex;
  }
  :global(html[data-system='mac']) .windows {
    display: none;
  }
  @container (max-width: 520px) {
    .windows {
      display: none;
    }
  }
</style>
