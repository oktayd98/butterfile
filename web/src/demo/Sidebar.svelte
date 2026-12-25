<script lang="ts">
  import type { DemoApp } from './app.svelte';
  import Icon from './Icon.svelte';

  let { app }: { app: DemoApp } = $props();
</script>

<div class="saved" role="group" aria-label="Saved servers">
  {#each app.groups as group (group.id)}
    {@const servers = app.servers.filter((server) => server.group === group.id)}
    <div class="group" data-color={group.color}>
      <button
        class="flat title"
        aria-expanded={group.open}
        onclick={() => (group.open = !group.open)}
      >
        <span class={['turn', { open: group.open }]}><Icon name="chevron" size={12} /></span>
        <span class="mark"></span>
        <span class="name">{group.name}</span>
        <span class="count">{servers.length}</span>
      </button>
      {#if group.open}
        {#each servers as server (server.id)}
          <button
            class={[
              'flat server',
              { known: server.connected, current: app.tab.server.id === server.id },
            ]}
            data-tour="server-{server.id}"
            onclick={() => app.open(server)}
          >
            <span class="name">{server.name}</span>
            <span class={['dot', { on: server.connected }]}></span>
          </button>
        {/each}
      {/if}
    </div>
  {/each}
</div>

<style>
  .saved {
    flex: none;
    width: 210px;
    padding: 10px 8px;
    overflow: hidden auto;
    border-right: 1px solid var(--line);
  }
  .group {
    margin-bottom: 8px;
  }
  .title,
  .server {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 8px !important;
    border-radius: 5px;
  }
  .title {
    font-weight: 600;
  }
  .turn {
    display: grid;
  }
  .turn.open {
    transform: rotate(90deg);
  }
  .mark {
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: var(--accent);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--mute);
    font-weight: 400;
  }
  .server {
    padding-left: 41px !important;
    color: var(--mute);
  }
  .server.known {
    color: var(--text);
  }
  .server.current,
  .server.current:hover {
    background: var(--tint);
    color: var(--ink);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border: 1px solid var(--dim);
    border-radius: 50%;
  }
  .dot.on {
    border-color: var(--good);
    background: var(--good);
  }
  @container (max-width: 700px) {
    .saved {
      display: none;
    }
  }
</style>
