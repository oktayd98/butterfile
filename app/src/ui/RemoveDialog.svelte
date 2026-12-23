<script lang="ts">
  import { api } from "../lib/api";
  import { count } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { names, folders, links }: { names: string[]; folders: number; links: number } = $props();
  const title = $derived(names.length === 1 ? `"${names[0]}" silinsin mi?` : `${count(names.length)} öğe silinsin mi?`);
  let progress = $state.raw<{ done: number; total: number } | null>(null);
  let running = $state(false);

  function start() {
    running = true;
    void store.remove((done, total) => (progress = { done, total }));
  }
  const close = () => (running ? void api.stopRemoval() : (store.removing = null));
</script>

<Modal width={440} label={running ? "Siliniyor" : title} onclose={close}>
  {#if running}
    <h2>Siliniyor</h2>
    <p>{progress ? `${count(progress.done)} / ${count(progress.total)} öğe silindi` : "Klasörlerin içi okunuyor…"}</p>
    <progress value={progress?.done} max={progress?.total || 1}></progress>
    <div class="acts"><button class="secondary" onclick={close}>Durdur</button></div>
  {:else}
    <h2>{title}</h2>
    <p>
      {#if folders === 1 && names.length === 1}Klasör, içindeki her şeyle birlikte silinir.
      {:else if folders}Seçilenler arasında {count(folders)} klasör var. Klasörler, içlerindeki her şeyle birlikte silinir.{/if}
      {#if links}Bağlantıların yalnızca kendisi silinir, gösterdikleri dosya veya klasör kalır.{/if}
      Bu işlem geri alınamaz.
    </p>
    <div class="acts">
      <button class="secondary danger" onclick={start}>Sil</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={close}>Vazgeç</button>
    </div>
  {/if}
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: #cfd1d8; }
  progress { display: block; width: 100%; height: 5px; margin-top: 14px; appearance: none; border: 0; }
  progress::-webkit-progress-bar { background: #44464f; border-radius: 3px; }
  progress::-webkit-progress-value { background: var(--ink); border-radius: 3px; }
  .danger { color: #ffb3a6; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
