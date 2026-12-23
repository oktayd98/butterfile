<script lang="ts">
  import { failure, type Server } from "../lib/api";
  import { colors } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { server }: { server: Server | null } = $props();

  // The dialog is rebuilt each time it opens; initial values are read once on purpose.
  // svelte-ignore state_referenced_locally
  const first = server;
  /** Values of the group list that are not a group id. */
  const [NONE, NEW] = ["", "new"];
  let host = $state(first?.host ?? "");
  let port = $state(String(first?.port ?? 22));
  let name = $state(first && first.name !== first.host ? first.name : "");
  let user = $state(first?.user ?? "");
  let kind = $state(first?.login.kind ?? "key");
  let keyPath = $state(first?.login.kind === "key" ? first.login.path : "");
  let secret = $state("");
  let group = $state((first && store.servers.get(first.id)?.group?.id) ?? NONE);
  let newName = $state("");
  let newColor = $state(Object.keys(colors).find((c) => !store.groups.some((g) => g.color === c)) ?? "purple");
  let error = $state("");
  let saving = $state(false);

  function problem(): string {
    const number = Number(port);
    const shown = name.trim() || host.trim();
    if (!host.trim()) return "Enter the server address.";
    if (/[\s/@]/.test(host.trim())) return "The address is only a server name or an IP, such as example.com.";
    if (!Number.isInteger(number) || number < 1 || number > 65535) return "The port must be between 1 and 65535.";
    if (!user.trim()) return "Enter the user name.";
    if (kind === "key" && !keyPath.trim()) return "Enter the path of the key file.";
    if (kind === "password" && !secret && first?.login.kind !== "password") return "Enter the password.";
    if (group === NEW && !newName.trim()) return "Enter a name for the new group.";
    for (const { server: other } of store.servers.values()) {
      if (other.id !== first?.id && other.name === shown) return `There is already a server named "${shown}".`;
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
        secret: secret || null, group: group === NEW ? null : group || null, newGroup: group === NEW ? { name: newName.trim(), color: newColor } : null,
      }, connect);
    } catch (e) {
      error = `Could not save: ${failure(e).message}.`;
    } finally {
      saving = false;
    }
  }
</script>

<Modal width={468} label={first ? "Edit server" : "Add server"} onclose={() => (store.dialog = null)}>
  <form onsubmit={(e) => { e.preventDefault(); void save(true); }} oninput={() => (error = "")} autocomplete="off">
    <h2>{first ? "Edit server" : "Add server"}</h2>
    <div class="two">
      <!-- svelte-ignore a11y_autofocus -->
      <label class="grow">Server address<input bind:value={host} placeholder="example.com or 192.0.2.10" spellcheck="false" autofocus /></label>
      <label class="port">Port<input bind:value={port} inputmode="numeric" /></label>
    </div>
    <div class="two">
      <label class="grow">Name in the list<input bind:value={name} placeholder="The address if left empty" /></label>
      <label class="grow">User name<input bind:value={user} spellcheck="false" /></label>
    </div>
    <div class="field">
      <span>Log in with</span>
      <div class="switch">
        <button class={{ on: kind === "key" }} type="button" aria-pressed={kind === "key"} onclick={() => { kind = "key"; secret = ""; }}>SSH key</button>
        <button class={{ on: kind === "password" }} type="button" aria-pressed={kind === "password"} onclick={() => { kind = "password"; secret = ""; }}>Password</button>
      </div>
    </div>
    {#if kind === "key"}
      <label>Key file<input bind:value={keyPath} placeholder="~/.ssh/id_ed25519" spellcheck="false" /></label>
      <label>Key passphrase<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "key" ? "Leave empty to keep it" : "Leave empty if there is none"} /></label>
    {:else}
      <label>Password<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "password" ? "Leave empty to keep it" : ""} />
        <small>Kept in the secure vault of the operating system.</small></label>
    {/if}
    <label>Group (optional)
      <select bind:value={group}>
        <option value={NONE}>No group</option>
        {#each store.groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
        <option value={NEW}>Create a new group</option>
      </select>
    </label>
    {#if group === NEW}
      <div class="two">
        <label class="grow">Name of the new group<input bind:value={newName} /></label>
        <div class="field"><span>Group color</span>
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
      <button type="button" class="h cancel" onclick={() => (store.dialog = null)}>Cancel</button>
      <button type="button" class="secondary" disabled={saving} onclick={() => save(false)}>Save</button>
      <button type="submit" class="primary" disabled={saving}>Save and connect</button>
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
