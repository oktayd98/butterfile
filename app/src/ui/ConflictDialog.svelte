<script lang="ts">
  import type { OnConflict, Transfer } from "../lib/api";
  import { count, date, items, size } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { transfer }: { transfer: Transfer } = $props();
  const files = $derived(transfer.conflicts);
  const one = $derived(files.length === 1);
  const newer = $derived(files.filter((f) => f.modified && f.oldModified && f.modified > f.oldModified).length);
  const close = () => (store.deciding = null);

  function choose(decision: OnConflict) {
    const chosen = transfer;
    close();
    void store.retry(chosen, decision);
  }
</script>

<Modal width={680} label="Files already exist" onclose={close}>
  <h2>{transfer.message}</h2>
  <p>Nothing has been {transfer.direction === "upload" ? "uploaded" : "downloaded"} yet. An overwritten file cannot be brought back.</p>
  <div class="files">
    <table>
      <thead><tr><th>File</th><th>New</th><th>Already there</th></tr></thead>
      <tbody>
        {#each files as file (file.name)}
          <tr>
            <td class="name" title={file.name}>{file.name}</td>
            {#each [[file.size, file.modified, file.oldModified], [file.oldSize, file.oldModified, file.modified]] as [bytes, own, other]}
              <td>{size(bytes!)}<br /><span class={{ later: own && other && own > other }}>{own ? date(own) : "No date"}{own && other && own > other ? ", newer" : ""}</span></td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if files.length === 200}<p class="more">Only the first {count(200)} files are listed.</p>{/if}
  <div class="acts">
    <button class="secondary danger" onclick={() => choose("overwrite")}>{one ? "Overwrite" : "Overwrite all"}</button>
    {#if !one}<button class="secondary" onclick={() => choose("newer")} title="{items(newer, "listed file")} would be overwritten">Overwrite older files only</button>{/if}
    <button class="secondary" onclick={() => choose("skip")}>{one ? "Skip" : "Skip these files"}</button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary" autofocus onclick={close}>Decide later</button>
  </div>
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--text); }
  .files { max-height: 300px; margin-top: 14px; overflow: auto; border: 1px solid var(--line); border-radius: 6px; }
  table { width: 100%; border-collapse: collapse; table-layout: fixed; }
  th { position: sticky; top: 0; padding: 7px 12px; background: var(--bar); text-align: left; font-weight: 600; color: var(--soft); }
  th:first-child { width: 42%; }
  td { padding: 7px 12px; border-top: 1px solid var(--line); vertical-align: top; }
  .name { overflow-wrap: anywhere; }
  td span { color: var(--soft); }
  td .later { color: var(--ink); font-weight: 600; }
  .more { margin-top: 8px; font-size: 13px; }
  .danger { color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; flex-wrap: wrap; gap: 8px; margin-top: 20px; }
</style>
