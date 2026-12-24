<script lang="ts">
  import { onMount } from 'svelte';
  import { playInView, Timeline } from '../lib/motion';

  const savedKey = 'Hy3KpW8vQz6RcT1mUeJ0nLfXb5sGdA9oYi2ZtMk7VrE';
  const newKey = 'q7Vd2nXkR4mZt0LbYw9sHcJ5uPfE1aGiN8oTxKvB3Dg';
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghkmnpqrstuvwxyz0123456789';

  let shownKey = $state(newKey);
  let checked = $state(false);
  let panel: HTMLElement;

  /** The first characters are right, the rest are still random. */
  const scramble = (settled: number) =>
    newKey.slice(0, settled) +
    Array.from(
      { length: newKey.length - settled },
      () => alphabet[Math.floor(Math.random() * alphabet.length)],
    ).join('');

  onMount(() => {
    const timeline = new Timeline();
    return playInView(
      panel,
      () => {
        timeline.clear();
        for (let settled = 0; settled <= newKey.length; settled++) {
          timeline.after(500 + settled * 35, () => (shownKey = scramble(settled)));
        }
      },
      () => {
        timeline.clear();
        shownKey = newKey;
      },
    );
  });
</script>

<div class="warning" bind:this={panel}>
  <div class="title">
    <svg width="26" height="26" viewBox="0 0 16 16" aria-hidden="true">
      <path d="M8 1.8L15 14H1z" fill="#e8c46a" />
      <path d="M8 6v4M8 12v.1" stroke="#1e1f23" stroke-width="1.6" stroke-linecap="round" />
    </svg>
    <strong>The key for db-01 has changed</strong>
  </div>
  <p>
    The connection was stopped. The server may have been reinstalled, but someone could also be
    trying to intercept your connection.
  </p>
  <div class="label">Saved key</div>
  <div class="key">SHA256:{savedKey}</div>
  <div class="label">Key the server sent just now</div>
  <div class="key new">SHA256:{shownKey}</div>
  <label>
    <input type="checkbox" bind:checked />
    I checked this change with the server admin
  </label>
  <div class="actions">
    <button class="save" disabled={!checked}>Save new key and connect</button>
    <button class="stop">Don’t connect</button>
  </div>
</div>

<style>
  .warning {
    padding: 30px;
    border-radius: 12px;
    background: var(--panel-raised);
    box-shadow:
      0 0 0 2px #e8c46a,
      22px 22px 0 #e8c46a;
    font-size: 16px;
    line-height: 1.5;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 10px;
  }

  .title svg {
    flex: none;
  }

  strong {
    font-size: 21px;
    line-height: 1.25;
  }

  p {
    margin-bottom: 20px;
    color: #cfd1d8;
  }

  .label {
    margin-bottom: 6px;
    color: var(--muted);
  }

  .key {
    margin-bottom: 14px;
    padding: 12px 14px;
    border-radius: 7px;
    background: #17181b;
    font: 14px/1.5 var(--mono);
    overflow-wrap: anywhere;
  }

  .key.new {
    box-shadow: inset 0 0 0 1px #e8c46a;
  }

  label {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    cursor: pointer;
  }

  input {
    flex: none;
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: var(--yellow);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 14px;
  }

  button {
    height: 46px;
    padding: 0 24px;
    border-radius: 7px;
  }

  .save {
    padding: 0 18px;
    background: #4a4d57;
    box-shadow: inset 0 0 0 1px #565963;
    color: #fff;
    transition:
      background 0.3s,
      color 0.3s;
  }

  .save:disabled {
    background: transparent;
    color: #b3b5bd;
  }

  .stop {
    background: var(--white);
    color: var(--panel);
    font-weight: 600;
  }

  @media (max-width: 900px) {
    .warning {
      margin-right: 14px;
      padding: 22px;
      box-shadow:
        0 0 0 2px #e8c46a,
        14px 14px 0 #e8c46a;
    }
  }
</style>
