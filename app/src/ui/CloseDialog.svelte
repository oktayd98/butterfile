<script lang="ts">
  import { api } from "../lib/api";
  import { items } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { count }: { count: number } = $props();
  let stopping = $state(false);
  const close = () => { if (!stopping) store.closing = null; };

  function stop() {
    stopping = true;
    void api.stopAndClose();
  }
  // Everything may finish while the question is open.
  let seen = false;
  $effect(() => {
    if (store.active) seen = true;
    else if (seen && !stopping) stop();
  });
</script>

<Modal width={440} label="Close Butterfile?" onclose={close}>
  <h2>{items(count, "transfer")} still running</h2>
  <p>Closing Butterfile stops {count === 1 ? "it" : "them"}. Files that are not complete are removed.</p>
  <div class="acts">
    <button class="secondary danger" disabled={stopping} onclick={stop}>{stopping ? "Stopping…" : "Stop and close"}</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary" autofocus disabled={stopping} onclick={close}>Keep open</button>
  </div>
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--text); }
  .danger { color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
