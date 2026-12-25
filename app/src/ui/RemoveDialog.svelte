<script lang="ts">
  import { api } from "../lib/api";
  import { count, items } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { names, folders, links }: { names: string[]; folders: number; links: number } = $props();
  const title = $derived(names.length === 1 ? `Delete "${names[0]}"?` : `Delete ${items(names.length)}?`);
  let progress = $state.raw<{ done: number; total: number } | null>(null);
  let running = $state(false);

  function start() {
    running = true;
    void store.remove((done, total) => (progress = { done, total }));
  }
  const close = () => (running ? void api.stopRemoval() : (store.removing = null));
</script>

<Modal width={440} label={running ? "Deleting" : title} onclose={close}>
  {#if running}
    <h2>Deleting</h2>
    <p>{progress ? `${count(progress.done)} of ${items(progress.total)} deleted` : "Reading the folders…"}</p>
    <progress value={progress?.done} max={progress?.total || 1}></progress>
    <div class="acts"><button class="secondary" onclick={close}>Stop</button></div>
  {:else}
    <h2>{title}</h2>
    <p>
      {#if folders === 1 && names.length === 1}The folder is deleted with everything in it.
      {:else if folders}The selection includes {items(folders, "folder")}. Folders are deleted with everything in them.{/if}
      {#if links}Only the links themselves are deleted; what they point to stays.{/if}
      This cannot be undone.
    </p>
    <div class="acts">
      <button class="secondary danger" onclick={start}>Delete</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={close}>Cancel</button>
    </div>
  {/if}
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--text); }
  progress { display: block; width: 100%; height: 5px; margin-top: 14px; appearance: none; border: 0; }
  progress::-webkit-progress-bar { background: var(--hover); border-radius: 3px; }
  progress::-webkit-progress-value { background: var(--ink); border-radius: 3px; }
  .danger { color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
