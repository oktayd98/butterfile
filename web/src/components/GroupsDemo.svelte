<script lang="ts">
  import type { Color } from '../demo/app.svelte';
  import Icon from '../demo/Icon.svelte';
  import '../demo/demo.css';

  const colors: Color[] = ['red', 'orange', 'green', 'teal', 'blue', 'purple', 'pink', 'gray'];

  // The dialog changes the group of the window in front.
  let saved = $state<{ name: string; color: Color }>({ name: 'Clients', color: 'purple' });
  let name = $state('Clients');
  let color = $state<Color>('purple');

  const windows = $derived([
    { group: 'Production', color: 'red', server: 'web-01', path: ['var', 'www', 'shop'] },
    { group: 'Staging', color: 'blue', server: 'staging-01', path: ['var', 'www', 'shop'] },
    { group: 'Storage', color: 'teal', server: 'shop-media', path: ['banners'] },
    { group: name.trim() || saved.name, color, server: 'atelier', path: ['home', 'site'] },
  ]);

  function save() {
    name = name.trim() || saved.name;
    saved = { name, color };
  }

  function cancel() {
    ({ name, color } = saved);
  }
</script>

<div class="stack">
  {#each windows as { group, color, server, path }, i (server)}
    <div class="app-ui window" style:--i={i} aria-hidden="true">
      <div data-color={color}>
        <div class="titles">
          <span class="tab"><i></i><b>{server}</b>{path.at(-1)}</span>
          <span class="buttons">
            <Icon name="minimize" size={14} /><Icon name="maximize" size={14} /><Icon
              name="close"
            />
          </span>
        </div>
        <div class="bar">
          <span class="tools"><Icon name="back" /><Icon name="forward" /></span>
          <div class="path">
            <span class="group">{group}</span>
            {#each [server, ...path] as part, at (at)}
              {#if at}<Icon name="chevron" size={12} />{/if}<span class="part">{part}</span>
            {/each}
          </div>
        </div>
      </div>
    </div>
  {/each}
  <form
    class="app-ui dialog"
    aria-label="Edit group"
    onsubmit={(event) => {
      event.preventDefault();
      save();
    }}
  >
    <h3>Edit group</h3>
    <label>Name <input bind:value={name} maxlength="24" autocomplete="off" /></label>
    <fieldset>
      <legend>Color</legend>
      {#each colors as choice (choice)}
        <button
          type="button"
          data-color={choice}
          aria-label={choice[0].toUpperCase() + choice.slice(1)}
          aria-pressed={choice === color}
          onclick={() => (color = choice)}
        ></button>
      {/each}
    </fieldset>
    <div class="actions">
      <button type="button" class="secondary" onclick={cancel}>Cancel</button>
      <button class="primary">Save</button>
    </div>
  </form>
</div>

<style>
  .stack {
    position: relative;
    height: 530px;
  }
  .window {
    position: absolute;
    top: calc(var(--i) * 88px);
    left: calc(var(--i) * 26px);
    width: min(560px, 100% - 78px);
    height: 138px;
    overflow: hidden;
    border-radius: 10px;
    box-shadow:
      0 0 0 1px var(--line),
      0 18px 40px -14px rgb(0 0 0 / 0.5);
  }
  .titles {
    display: flex;
    align-items: flex-end;
    height: 42px;
    padding-left: 8px;
    border-bottom: 2px solid var(--fill);
    background: var(--deep);
    transition: border-color 0.3s;
  }
  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 188px;
    height: 34px;
    padding: 0 12px;
    border-radius: 8px 8px 0 0;
    background: var(--fill);
    color: #fff;
    white-space: nowrap;
    transition: background-color 0.3s;
  }
  .tab i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: #fff;
  }
  .tab b,
  .part:last-child {
    font-weight: 600;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 30px;
    height: 40px;
    margin-left: auto;
    padding-right: 16px;
    color: var(--text);
  }
  .bar {
    display: flex;
    align-items: center;
    height: 50px;
    padding: 0 10px;
    background: var(--bar);
  }
  .tools {
    display: flex;
    gap: 24px;
    padding: 0 18px 0 8px;
    color: var(--dim);
  }
  .path {
    display: flex;
    align-items: center;
    gap: 9px;
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 5px;
    overflow: hidden;
    border-radius: 6px;
    background: var(--tint);
    white-space: nowrap;
    transition: background-color 0.3s;
  }
  .group {
    flex: none;
    height: 24px;
    padding: 0 9px;
    border-radius: 4px;
    background: var(--fill);
    color: #fff;
    font-weight: 600;
    line-height: 24px;
    transition: background-color 0.3s;
  }
  form.dialog {
    position: absolute;
    right: 0;
    bottom: 0;
    display: grid;
    gap: 14px;
    width: 310px;
    padding: 20px;
    border-radius: 10px;
    background: var(--bar);
    box-shadow:
      0 0 0 1px var(--line),
      0 24px 60px -12px rgb(0 0 0 / 0.55);
  }
  form h3 {
    margin: 0 !important;
    font-size: 18px !important;
  }
  label {
    display: grid;
    gap: 5px;
  }
  fieldset {
    display: flex;
    justify-content: space-between;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 3px;
    padding: 0;
  }
  fieldset button {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 7px;
  }
  fieldset button::before {
    content: '';
    width: 20px;
    height: 20px;
    border-radius: 4px;
    background: var(--accent);
  }
  fieldset button[aria-pressed='true'] {
    box-shadow: inset 0 0 0 2px var(--ink);
  }
  .actions {
    margin: 0 !important;
  }
  @media (max-width: 720px) {
    .stack {
      height: 590px;
    }
    .window {
      top: calc(var(--i) * 82px);
      left: calc(var(--i) * 14px);
      width: calc(100% - 42px);
    }
    .buttons,
    .tools,
    .part:not(:last-child),
    .path :global(svg) {
      display: none;
    }
    form.dialog {
      width: min(310px, 100%);
    }
  }
</style>
