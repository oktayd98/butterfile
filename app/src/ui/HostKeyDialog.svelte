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
  <Modal width={520} label="Sunucuya ilk bağlantı" onclose={() => store.answer(question, false)}>
    <h2>{name} sunucusuna ilk bağlantın</h2>
    <p>Doğru sunucuya bağlandığından emin olmak için aşağıdaki parmak izini, sunucu yöneticinin verdiği değerle karşılaştır.</p>
    <div class="top"><span>{question.host}:{question.port}, {question.algorithm}</span>
      <button class="h copy" onclick={() => copy(question.fingerprint)}>{copied ? "Kopyalandı" : "Kopyala"}</button></div>
    <code>{question.fingerprint}</code>
    <p class="after">Onaylarsan bu anahtar kaydedilir ve bir daha sorulmaz.</p>
    <div class="acts">
      <button class="secondary" onclick={() => store.answer(question, false)}>Vazgeç</button>
      <button class="primary" onclick={() => store.answer(question, true)}>Güven ve bağlan</button>
    </div>
  </Modal>
{:else if changed}
  <Modal width={520} label="Sunucu anahtarı değişti" onclose={() => (store.changedKey = null)}>
    <h2 class="warn"><Warning size={24} />{changed.server.name} sunucusunun kimliği değişmiş</h2>
    <p>Bağlantı durduruldu. Sunucu yeniden kurulmuş olabilir; ama biri araya girip bağlantını dinlemeye çalışıyor da olabilir.</p>
    <div class="top">Kayıtlı anahtar</div>
    <code>{changed.expected}</code>
    <div class="top later">Sunucunun şimdi gönderdiği anahtar</div>
    <code class="new">{changed.presented}</code>
    <label><input type="checkbox" bind:checked={sure} />Değişikliği sunucu yöneticisiyle doğruladım</label>
    <div class="acts">
      <button class="secondary" disabled={!sure} onclick={() => store.trustChanged()}>Yeni anahtarı kaydet ve bağlan</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={() => (store.changedKey = null)}>Bağlanma</button>
    </div>
  </Modal>
{/if}

<style>
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  .warn { display: flex; align-items: center; gap: 12px; }
  p { margin: 0 0 16px; font-size: 14px; line-height: 1.5; color: #cfd1d8; }
  .after { margin: 12px 0 0; color: var(--soft); }
  .top { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; color: var(--soft); }
  .later { margin-top: 12px; }
  .copy { height: 28px; padding: 0 10px; border-radius: 5px; color: var(--ink); }
  code { display: block; padding: 11px 12px; border-radius: 6px; background: #17181b; font: 13px/1.5 var(--mono); overflow-wrap: anywhere; user-select: text; }
  .new { box-shadow: inset 0 0 0 1px #e8c46a; }
  label { display: flex; align-items: center; gap: 10px; margin-top: 16px; min-height: 28px; font-size: 14px; }
  input { width: 17px; height: 17px; margin: 0; accent-color: var(--ink); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
