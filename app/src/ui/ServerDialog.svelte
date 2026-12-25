<script lang="ts">
  import { onMount } from "svelte";
  import { parseAddress } from "../lib/address";
  import { api, failure, type Server } from "../lib/api";
  import { colorOf, freeColor } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  /** `group`: where a new server starts. */
  let { server, group: start }: { server: Server | null; group?: string } = $props();

  // The dialog is rebuilt each time it opens; initial values are read once on purpose.
  // svelte-ignore state_referenced_locally
  const first = server;
  /** Choices of the group that are not a group id. */
  const [NONE, NEW] = ["", "new"];
  let host = $state(first?.host ?? "");
  let port = $state(String(first?.port ?? 22));
  let name = $state(first && first.name !== first.host ? first.name : "");
  let user = $state(first?.user ?? "");
  let kind = $state(first?.login.kind ?? "key");
  let keyPath = $state(first?.login.kind === "key" ? first.login.path : "");
  let secret = $state("");
  // svelte-ignore state_referenced_locally
  let group = $state((first ? store.servers.get(first.id)?.group?.id : start) ?? NONE);
  let newName = $state("");
  let newColor = $state(freeColor(store.groups));
  /** Private keys found on this computer. */
  let found = $state.raw<string[]>([]);
  /** What to correct, and the id of the field it is about. */
  let error = $state.raw<{ text: string; field?: string } | null>(null);
  let saving = $state(false);

  onMount(async () => {
    found = await api.sshKeys().catch(() => []);
    if (!first && !keyPath && found.length) keyPath = found[0];
  });

  /** Spreads a pasted "ssh me@example.com -p 2222" over the fields it belongs to. */
  function split() {
    const parts = parseAddress(host);
    host = parts.host;
    if (parts.port) port = String(parts.port);
    if (parts.user) user = parts.user;
    if (parts.key) [kind, keyPath] = ["key", parts.key];
  }

  function problem(): { text: string; field: string } | null {
    const number = Number(port);
    const shown = name.trim() || host.trim();
    if (!host.trim()) return { field: "host", text: "Enter the server address." };
    if (/[\s/@]/.test(host.trim())) return { field: "host", text: "The address is only a server name or an IP, such as example.com." };
    if (!Number.isInteger(number) || number < 1 || number > 65535) return { field: "port", text: "The port must be between 1 and 65535." };
    if (!user.trim()) return { field: "user", text: "Enter the user name." };
    if (kind === "key" && !keyPath.trim()) return { field: "key", text: "Enter the path of the key file." };
    if (kind === "password" && !secret && first?.login.kind !== "password") return { field: "password", text: "Enter the password." };
    for (const { server: other } of store.servers.values()) {
      if (other.id !== first?.id && other.name === shown) return { field: "name", text: `There is already a server named "${shown}".` };
    }
    if (group === NEW && !newName.trim()) return { field: "group", text: "Enter a name for the new group." };
    if (group === NEW && store.groupNamed(newName.trim())) return { field: "group", text: `There is already a group named "${newName.trim()}".` };
    return null;
  }

  async function save(connect: boolean) {
    if (saving) return;
    split();
    error = problem();
    if (error) return document.getElementById(`server-${error.field}`)?.focus();
    saving = true;
    try {
      await store.save({
        id: first?.id ?? null, name: name.trim() || host.trim(), host: host.trim(), port: Number(port), user: user.trim(),
        login: kind === "key" ? { kind, path: keyPath.trim() } : { kind: "password" },
        secret: secret || null, group: group === NEW ? null : group || null, newGroup: group === NEW ? { name: newName.trim(), color: newColor } : null,
      }, connect);
    } catch (e) {
      error = { text: `Could not save: ${failure(e).message}.` };
    } finally {
      saving = false;
    }
  }
</script>

{#snippet wrong(field: string)}{#if error?.field === field}<output id="server-wrong" role="alert">{error.text}</output>{/if}{/snippet}

<Modal width={500} label={first ? "Edit server" : "Add server"} onclose={() => (store.dialog = null)}>
  <form onsubmit={(e) => { e.preventDefault(); void save(true); }} oninput={() => (error = null)} autocomplete="off">
    <h2>{first ? "Edit server" : "Add server"}</h2>
    <div class="field">
      <div class="two">
        <!-- svelte-ignore a11y_autofocus -->
        <label class="grow">Server address<input id="server-host" bind:value={host} placeholder="example.com or 192.0.2.10" spellcheck="false" autofocus
          aria-invalid={error?.field === "host"} onblur={split} onpaste={() => setTimeout(split)} /></label>
        <label class="port">Port<input id="server-port" bind:value={port} inputmode="numeric" aria-invalid={error?.field === "port"} /></label>
      </div>
      {@render wrong("host")}{@render wrong("port")}
      {#if !first && !host}<small>You can also paste a whole command, such as ssh me@example.com -p 2222.</small>{/if}
    </div>
    <div class="field">
      <label>User name<input id="server-user" bind:value={user} spellcheck="false" aria-invalid={error?.field === "user"} /></label>
      {@render wrong("user")}
    </div>
    <div class="field">
      <span>Log in with</span>
      <div class="switch">
        <button class={{ on: kind === "key" }} type="button" aria-pressed={kind === "key"} onclick={() => { kind = "key"; secret = ""; error = null; }}>SSH key</button>
        <button class={{ on: kind === "password" }} type="button" aria-pressed={kind === "password"} onclick={() => { kind = "password"; secret = ""; error = null; }}>Password</button>
      </div>
    </div>
    {#if kind === "key"}
      <div class="field">
        <div class="two">
          <label class="grow">Key file<input id="server-key" bind:value={keyPath} placeholder="~/.ssh/id_ed25519" spellcheck="false" aria-invalid={error?.field === "key"} /></label>
          <label class="grow">Key passphrase<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "key" ? "Leave empty to keep it" : "Leave empty if there is none"} /></label>
        </div>
        {@render wrong("key")}
        {#if found.some((path) => path !== keyPath)}
          <div class="found"><small>Found on this computer:</small>
            {#each found as path (path)}<button type="button" class={["chip", { on: path === keyPath }]} aria-pressed={path === keyPath} onclick={() => { keyPath = path; error = null; }}>{path.replace("~/.ssh/", "")}</button>{/each}
          </div>
        {/if}
      </div>
    {:else}
      <div class="field">
        <label>Password<input id="server-password" type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "password" ? "Leave empty to keep it" : ""} aria-invalid={error?.field === "password"} /></label>
        {@render wrong("password")}
        <small>Kept in the secure vault of the operating system.</small>
      </div>
    {/if}
    <hr />
    <div class="field">
      <label>Name in the list<input id="server-name" bind:value={name} placeholder={host.trim() || "The address if left empty"} aria-invalid={error?.field === "name"} /></label>
      {@render wrong("name")}
    </div>
    <div class="field" role="radiogroup" aria-label="Group">
      <span>Group</span>
      <div class="groups">
        <label class={["chip", { on: group === NONE }]}><input type="radio" bind:group value={NONE} />No group</label>
        {#each store.groups as g (g.id)}
          <label class={["chip", { on: group === g.id }]}><input type="radio" bind:group value={g.id} /><i style:background={colorOf(g.color).line}></i><span>{g.name}</span></label>
        {/each}
        <label class={["chip", { on: group === NEW }]}><input type="radio" bind:group value={NEW} /><Icon name="plus" size={12} />New group</label>
      </div>
      {#if group === NEW}
        <div class="two new">
          <!-- svelte-ignore a11y_autofocus -->
          <input class="grow" id="server-group" bind:value={newName} aria-label="Name of the new group" placeholder="Name of the new group" aria-invalid={error?.field === "group"} autofocus />
          <ColorPicker bind:value={newColor} />
        </div>
        {@render wrong("group")}
      {/if}
    </div>
    {#if error && !error.field}<output role="alert">{error.text}</output>{/if}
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
  hr { width: 100%; margin: 2px 0; border: 0; border-top: 1px solid var(--frame); }
  .two { display: flex; gap: 12px; align-items: flex-end; }
  label:not(.chip), .field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .grow { flex: 1; }
  .port { width: 84px; }
  input:not([type="radio"]) { width: 100%; height: 36px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  input::placeholder { color: var(--mute); }
  input[aria-invalid="true"] { border-color: var(--danger); }
  small { font-size: 12px; color: var(--soft); }
  .switch { grid-template-columns: 1fr 1fr; }
  .groups, .found { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .groups { max-height: 104px; overflow-y: auto; }
  .chip { position: relative; display: flex; align-items: center; gap: 7px; max-width: 100%; height: 30px; padding: 0 11px; border-radius: 6px; background: var(--button); box-shadow: inset 0 0 0 1px transparent; }
  .chip:hover { background: var(--hover); }
  .chip.on { box-shadow: inset 0 0 0 2px var(--ink); }
  .chip:has(:focus-visible) { box-shadow: inset 0 0 0 2px var(--ink), inset 0 0 0 4px var(--bg); }
  .chip input { appearance: none; position: absolute; inset: 0; margin: 0; outline: 0; }
  .chip span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .found .chip { height: 26px; padding: 0 9px; font-size: 12px; }
  .chip i { width: 9px; height: 9px; flex: none; border-radius: 2px; }
  .new { align-items: center; margin-top: 4px; }
  output { color: var(--danger); }
  /* The buttons stay in view when a small window makes the form scroll. */
  .acts { position: sticky; bottom: -20px; display: flex; gap: 8px; margin: -2px 0 -20px; padding: 8px 0 20px; background: var(--bar); }
  .cancel { height: 36px; padding: 0 14px; border-radius: 6px; margin-right: auto; }
</style>
