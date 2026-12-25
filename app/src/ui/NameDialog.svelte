<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { failure } from "../lib/api";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { old, isDir }: { old: string | null; isDir: boolean } = $props();
  const title = $derived(old !== null ? "Rename" : isDir ? "New folder" : "New file");
  let name = $state(untrack(() => old ?? ""));
  let error = $state("");
  let saving = $state(false);
  let input: HTMLInputElement;

  onMount(() => {
    input.focus();
    // The extension usually stays the same, so only the part before it is selected.
    const dot = isDir ? -1 : name.lastIndexOf(".");
    input.setSelectionRange(0, dot > 0 ? dot : name.length);
  });

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const wanted = old === null ? name.trim() : name;
    if (saving || !wanted.trim()) return;
    if (wanted.includes("/") || wanted === "." || wanted === "..") {
      error = 'A name cannot contain "/" or be "." or "..".';
      return;
    }
    saving = true;
    error = "";
    try {
      await store.applyName(wanted);
    } catch (e) {
      const failed = failure(e);
      error = failed.code === "exists" ? `"${wanted}" already exists in this folder.` : `That did not work: ${failed.message}.`;
      saving = false;
      input.focus();
    }
  }
</script>

<Modal width={420} label={title} onclose={() => !saving && (store.naming = null)}>
  <form onsubmit={save}>
    <h2>{title}</h2>
    <input bind:this={input} bind:value={name} aria-label={isDir ? "Folder name" : "File name"} spellcheck="false" autocomplete="off" />
    {#if error}<output>{error}</output>{/if}
    <div class="acts">
      <button type="button" class="secondary" disabled={saving} onclick={() => (store.naming = null)}>Cancel</button>
      <button type="submit" class="primary" disabled={saving || !name.trim()}>{old === null ? "Create" : "Rename"}</button>
    </div>
  </form>
</Modal>

<style>
  h2 { margin: 0 0 14px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  input { width: 100%; height: 36px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  output { display: block; margin-top: 10px; color: var(--danger); overflow-wrap: anywhere; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
