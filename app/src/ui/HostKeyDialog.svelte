<script lang="ts">
  import type { HostKeyQuestion } from "../lib/api";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";
  import Warning from "./Warning.svelte";

  let { question = null }: { question?: HostKeyQuestion | null } = $props();
  const changed = $derived(store.changedKey);
  let copied = $state(false);
  let sure = $state(false);

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    copied = true;
  }
</script>

{#if question}
  {const name = $derived(store.name(question.server))}
  <Modal width={520} label="First connection to the server" onclose={() => store.answer(question, false)}>
    <h2>First connection to {name}</h2>
    <p>To be sure this is the right server, compare the fingerprint below with the one from your server administrator.</p>
    <div class="top"><span>{question.host}:{question.port}, {question.algorithm}</span>
      <button class="h copy" onclick={() => copy(question.fingerprint)}>{copied ? "Copied" : "Copy"}</button></div>
    <code>{question.fingerprint}</code>
    <p class="after">If you approve, this key is saved and you are not asked again.</p>
    <div class="acts">
      <button class="secondary" onclick={() => store.answer(question, false)}>Cancel</button>
      <button class="primary" onclick={() => store.answer(question, true)}>Trust and connect</button>
    </div>
  </Modal>
{:else if changed}
  <Modal width={520} label="The server key has changed" onclose={() => (store.changedKey = null)}>
    <h2 class="warn"><Warning size={24} />The identity of {changed.server.name} has changed</h2>
    <p>The connection was stopped. The server may have been reinstalled, but someone may also be trying to intercept your connection.</p>
    <div class="top">Saved key</div>
    <code>{changed.expected}</code>
    <div class="top later">Key the server sent now</div>
    <code class="new">{changed.presented}</code>
    <label><input type="checkbox" bind:checked={sure} />I verified the change with the server administrator</label>
    <div class="acts">
      <button class="secondary" disabled={!sure} onclick={() => store.trustChanged()}>Save the new key and connect</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={() => (store.changedKey = null)}>Do not connect</button>
    </div>
  </Modal>
{/if}

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  .warn { display: flex; align-items: center; gap: 12px; }
  p { margin: 0 0 16px; font-size: 14px; line-height: 1.5; color: var(--text); }
  .after { margin: 12px 0 0; color: var(--soft); }
  .top { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; color: var(--soft); }
  .later { margin-top: 12px; }
  .copy { height: 28px; padding: 0 10px; border-radius: 5px; color: var(--ink); }
  code { display: block; padding: 11px 12px; border-radius: 6px; background: var(--deep); font: 13px/1.5 var(--mono); overflow-wrap: anywhere; user-select: text; }
  .new { box-shadow: inset 0 0 0 1px var(--warn); }
  label { display: flex; align-items: center; gap: 10px; margin-top: 16px; min-height: 28px; font-size: 14px; }
  input { width: 17px; height: 17px; margin: 0; accent-color: var(--ink); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
