<script lang="ts">
  import { failure, type Server } from "../lib/api";
  import { colors } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { server }: { server: Server | null } = $props();

  // The dialog is rebuilt each time it opens; initial values are read once on purpose.
  // svelte-ignore state_referenced_locally
  const first = server;
  let host = $state(first?.host ?? "");
  let port = $state(String(first?.port ?? 22));
  let name = $state(first && first.name !== first.host ? first.name : "");
  let user = $state(first?.user ?? "");
  let kind = $state(first?.login.kind ?? "key");
  let keyPath = $state(first?.login.kind === "key" ? first.login.path : "");
  let secret = $state("");
  let group = $state((first && store.servers.get(first.id)?.group.id) ?? store.groups[0]?.id ?? "");
  let newName = $state("");
  let newColor = $state(Object.keys(colors).find((c) => !store.groups.some((g) => g.color === c)) ?? "purple");
  let error = $state("");
  let saving = $state(false);

  function problem(): string {
    const number = Number(port);
    const shown = name.trim() || host.trim();
    if (!host.trim()) return "Sunucu adresini yaz.";
    if (/[\s/@]/.test(host.trim())) return "Adrese yalnızca sunucu adını veya IP'yi yaz, örneğin ornek.com.";
    if (!Number.isInteger(number) || number < 1 || number > 65535) return "Port 1 ile 65535 arasında olmalı.";
    if (!user.trim()) return "Kullanıcı adını yaz.";
    if (kind === "key" && !keyPath.trim()) return "Anahtar dosyasının yolunu yaz.";
    if (kind === "password" && !secret && first?.login.kind !== "password") return "Parolayı yaz.";
    if (!group && !newName.trim()) return "Yeni grubun adını yaz.";
    for (const { server: other } of store.servers.values()) {
      if (other.id !== first?.id && other.name === shown) return `"${shown}" adında bir sunucu zaten var.`;
    }
    return "";
  }

  async function save(connect: boolean) {
    error = problem();
    if (error || saving) return;
    saving = true;
    try {
      await store.save({
        id: first?.id ?? null, name: name.trim() || host.trim(), host: host.trim(), port: Number(port), user: user.trim(),
        login: kind === "key" ? { kind, path: keyPath.trim() } : { kind: "password" },
        secret: secret || null, group: group || null, newGroup: group ? null : { name: newName.trim(), color: newColor },
      }, connect);
    } catch (e) {
      error = `Kaydedilemedi: ${failure(e).message}.`;
    } finally {
      saving = false;
    }
  }
</script>

<Modal width={468} label={first ? "Sunucuyu düzenle" : "Sunucu ekle"} onclose={() => (store.dialog = null)}>
  <form onsubmit={(e) => { e.preventDefault(); void save(true); }} oninput={() => (error = "")} autocomplete="off">
    <h2>{first ? "Sunucuyu düzenle" : "Sunucu ekle"}</h2>
    <div class="two">
      <!-- svelte-ignore a11y_autofocus -->
      <label class="grow">Sunucu adresi<input bind:value={host} placeholder="ornek.com veya 192.0.2.10" spellcheck="false" autofocus /></label>
      <label class="port">Port<input bind:value={port} inputmode="numeric" /></label>
    </div>
    <div class="two">
      <label class="grow">Listede görünecek ad<input bind:value={name} placeholder="Boşsa adres kullanılır" /></label>
      <label class="grow">Kullanıcı adı<input bind:value={user} spellcheck="false" /></label>
    </div>
    <div class="field">
      <span>Giriş yöntemi</span>
      <div class="switch">
        <button class={{ on: kind === "key" }} type="button" aria-pressed={kind === "key"} onclick={() => { kind = "key"; secret = ""; }}>SSH anahtarı</button>
        <button class={{ on: kind === "password" }} type="button" aria-pressed={kind === "password"} onclick={() => { kind = "password"; secret = ""; }}>Parola</button>
      </div>
    </div>
    {#if kind === "key"}
      <label>Anahtar dosyası<input bind:value={keyPath} placeholder="~/.ssh/id_ed25519" spellcheck="false" /></label>
      <label>Anahtarın parolası<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "key" ? "Değiştirmeyeceksen boş bırak" : "Yoksa boş bırak"} /></label>
    {:else}
      <label>Parola<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "password" ? "Değiştirmeyeceksen boş bırak" : ""} />
        <small>İşletim sisteminin güvenli kasasında saklanır.</small></label>
    {/if}
    <label>Grup
      <select bind:value={group}>
        {#each store.groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
        <option value="">Yeni grup oluştur</option>
      </select>
    </label>
    {#if !group}
      <div class="two">
        <label class="grow">Yeni grubun adı<input bind:value={newName} /></label>
        <div class="field"><span>Grup rengi</span>
          <div class="colors">
            {#each Object.entries(colors) as [key, color] (key)}
              <button class={{ on: newColor === key }} type="button" aria-label={color.label} aria-pressed={newColor === key} title={color.label} onclick={() => (newColor = key)}><span style:background={color.line}></span></button>
            {/each}
          </div>
        </div>
      </div>
    {/if}
    {#if error}<output>{error}</output>{/if}
    <div class="acts">
      <button type="button" class="h cancel" onclick={() => (store.dialog = null)}>Vazgeç</button>
      <button type="button" class="secondary" disabled={saving} onclick={() => save(false)}>Kaydet</button>
      <button type="submit" class="primary" disabled={saving}>Kaydet ve bağlan</button>
    </div>
  </form>
</Modal>

<style>
  form { display: flex; flex-direction: column; gap: 14px; }
  h2 { margin: 0 0 2px; font-size: 20px; line-height: 1.2; font-weight: 600; }
  .two { display: flex; gap: 12px; align-items: flex-end; }
  label, .field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .grow { flex: 1; }
  .port { width: 84px; }
  input, select { width: 100%; height: 36px; padding: 0 11px; border: 1px solid #565963; border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  input::placeholder { color: #a9abb4; }
  small { font-size: 12px; color: var(--soft); }
  .switch { display: grid; grid-template-columns: 1fr 1fr; gap: 3px; padding: 3px; border-radius: 7px; background: var(--bg); }
  .switch button { height: 30px; border-radius: 5px; }
  .switch .on { background: #4a4d57; }
  .colors { display: flex; gap: 4px; height: 36px; align-items: center; }
  .colors button { width: 30px; height: 30px; display: grid; place-items: center; border-radius: 7px; border: 2px solid transparent; }
  .colors .on { border-color: #fff; }
  .colors span { width: 18px; height: 18px; border-radius: 4px; }
  output { color: #ffb3a6; }
  .acts { display: flex; gap: 8px; margin-top: 6px; }
  .cancel { height: 36px; padding: 0 14px; border-radius: 6px; margin-right: auto; }
</style>
