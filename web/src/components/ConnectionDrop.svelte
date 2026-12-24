<script lang="ts">
  import { onMount } from 'svelte';
  import { Timeline } from '../lib/motion';
  import FileIcon from './FileIcon.svelte';

  type Connection = 'lost' | 'connecting' | 'connected';

  const labels: Record<Connection, { message: string; action: string }> = {
    lost: { message: 'Lost connection to web-01', action: 'Reconnect' },
    connecting: { message: 'Reconnecting to web-01', action: 'Connecting…' },
    connected: { message: 'Connected to web-01', action: 'Drop it again' },
  };

  let connection = $state<Connection>('lost');
  const timeline = new Timeline();

  function act() {
    if (connection === 'connected') {
      connection = 'lost';
    } else if (connection === 'lost') {
      connection = 'connecting';
      timeline.after(1100, () => (connection = 'connected'));
    }
  }

  onMount(() => () => timeline.clear());
</script>

<div class="tab" class:connected={connection === 'connected'}>
  <div class="bar">
    <output>{labels[connection].message}</output>
    <button onclick={act}>{labels[connection].action}</button>
  </div>
  <div class="files">
    <div><FileIcon folder />releases</div>
    <div><FileIcon />deploy.sh</div>
    <div><FileIcon />nginx.conf</div>
  </div>
</div>

<style>
  .tab {
    border-radius: 10px;
    background: var(--panel);
    font-size: 15px;
    overflow: hidden;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 10px 12px 10px 16px;
    background: #3a3426;
    transition: background 0.4s;
  }

  .connected .bar {
    background: #24382c;
  }

  output {
    flex: 1;
    min-width: 150px;
    font-weight: 600;
  }

  button {
    height: 44px;
    padding: 0 16px;
    border-radius: 7px;
    background: var(--white);
    color: var(--panel);
    font-weight: 600;
  }

  .files {
    padding: 8px 16px 12px;
    opacity: 0.6;
    transition: opacity 0.5s;
  }

  .connected .files {
    opacity: 1;
  }

  .files > div {
    display: flex;
    align-items: center;
    gap: 11px;
    height: 38px;
  }
</style>
