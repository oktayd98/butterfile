<script lang="ts">
  import { count, last } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { server, from, names, to, conflicts }: { server: string; from: string; names: string[]; to: string; conflicts: string[] } = $props();
  const title = $derived(conflicts.length === 1 ? `"${conflicts[0]}" zaten var` : `${count(conflicts.length)} dosya zaten var`);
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
    {last(to)} klasöründe aynı adlı {conflicts.length === 1 ? "bir dosya" : "dosyalar"} var. Üzerine yazarsan
    {conflicts.length === 1 ? "oradaki eski dosya" : "oradaki eski dosyalar"} geri getirilemez.
  </p>
  <div class="acts">
    <button class="secondary danger" onclick={() => move(names, conflicts)}>Üzerine yaz</button>
    {#if others.length}<button class="secondary" onclick={() => move(others, [])}>Yalnızca diğerlerini taşı</button>{/if}
    <!-- svelte-ignore a11y_autofocus -->
    <button class="primary" autofocus onclick={close}>Vazgeç</button>
  </div>
</Modal>

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: #cfd1d8; }
  .danger { color: #ffb3a6; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
