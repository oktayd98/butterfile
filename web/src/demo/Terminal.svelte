<script lang="ts">
  import type { DemoApp } from './app.svelte';
  import { prompt } from './shell';

  interface Props {
    app: DemoApp;
    /** Text that is being typed by the tour. */
    typed?: string;
  }

  let { app, typed = $bindable('') }: Props = $props();
  const server = $derived(app.tab.server);
  let box = $state<HTMLDivElement>();
  let input = $state<HTMLInputElement>();

  $effect(() => {
    void server.lines.length;
    if (box) box.scrollTop = box.scrollHeight;
  });

  function key(event: KeyboardEvent) {
    if (event.key !== 'Enter') return;
    app.type(server, typed);
    typed = '';
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="terminal" bind:this={box} onclick={() => input?.focus({ preventScroll: true })}>
  {#each server.lines as line, i (i)}
    <pre><b>{line.prompt.slice(0, line.prompt.indexOf('$') + 1)}</b>{line.prompt.slice(
        line.prompt.indexOf('$') + 1,
      )}{line.text ? `\n${line.text}` : ''}</pre>
  {/each}
  <label>
    <b>{prompt(server.shell)}</b>
    <input
      aria-label="Command"
      autocapitalize="off"
      autocomplete="off"
      spellcheck="false"
      placeholder={server.lines.length ? '' : 'type help'}
      bind:this={input}
      bind:value={typed}
      onkeydown={key}
    />
  </label>
</div>

<style>
  .terminal {
    height: 100%;
    padding: 4px 18px 12px;
    overflow-y: auto;
    overscroll-behavior: contain;
    cursor: text;
  }
  .terminal,
  pre,
  .terminal input:not([type='checkbox']) {
    font:
      12.5px/1.55 'JetBrains Mono Variable',
      monospace;
  }
  pre {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  b {
    color: var(--good);
    font-weight: 400;
  }
  label {
    display: flex;
    gap: 8px;
  }
  label b {
    white-space: nowrap;
  }
  .terminal input:not([type='checkbox']) {
    flex: 1;
    min-width: 40px;
    height: auto;
    padding: 0;
    border: 0;
    border-radius: 0;
    background: none;
    outline: 0;
  }
  /* Smaller text would make iPhones zoom in when the field is tapped. */
  @media (pointer: coarse) {
    .terminal input:not([type='checkbox']) {
      font-size: 16px;
    }
  }
</style>
