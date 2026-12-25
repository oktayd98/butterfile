<script lang="ts">
  import { items, last } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { server, from, names, to, conflicts }: { server: string; from: string; names: string[]; to: string; conflicts: string[] } = $props();
  const title = $derived(conflicts.length === 1 ? `"${conflicts[0]}" already exists` : `${items(conflicts.length, "file")} already exist`);
  const others = $derived(names.filter((name) => !conflicts.includes(name)));

  const close = () => (store.replacing = null);
  function move(chosen: string[], overwrite: string[]) {
    const args = [server, from, chosen, to] as const;
    close();
    void store.move(...args, { overwrite });
  }
</script>

<Modal width={480} label={title} onclose={close}>
  <h2>{title}</h2>
  <p>
    {last(to)} already has {conflicts.length === 1 ? "a file with this name" : "files with these names"}. If you overwrite
    {conflicts.length === 1 ? "it, the old file" : "them, the old files"} cannot be brought back.
  </p>
  <div class="acts">
    <button class="secondary danger" onclick={() => move(names, conflicts)}>Overwrite</button>
    {#if others.length}<button class="secondary" onclick={() => move(others, [])}>Move only the others</button>{/if}
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary" autofocus onclick={close}>Cancel</button>
  </div>
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--text); }
  .danger { color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
