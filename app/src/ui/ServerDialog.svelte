<script lang="ts">
  import { onMount } from "svelte";
  import { parseAddress } from "../lib/address";
  import { api, failure, type Server } from "../lib/api";
  import { freeColor } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import Modal from "./Modal.svelte";

  /** `group`: where a new server starts. */
  let { server, group: start }: { server: Server | null; group?: string } = $props();

  // The dialog is rebuilt each time it opens; initial values are read once on purpose.
  // svelte-ignore state_referenced_locally
  const first = server;
  /** Values of the lists that are not a group id or a path. */
  const [NONE, NEW] = ["", "new"];
  const s3 = first?.login.kind === "s3" ? first.login : null;
  /** `s3`: another service than Amazon's, which needs an address. */
  let type = $state<"sftp" | "amazon" | "s3">(!s3 ? "sftp" : first?.host ? "s3" : "amazon");
  let region = $state(s3?.region ?? "");
  let bucket = $state(s3?.bucket ?? "");
  let host = $state(first?.host ?? "");
  let port = $state(String(s3 ? 22 : first?.port ?? 22));
  let name = $state(first && first.name !== first.host && first.name !== s3?.bucket ? first.name : "");
  let user = $state(first?.user ?? "");
  let kind = $state<"key" | "password">(first?.login.kind === "password" ? "password" : "key");
  let keyPath = $state(first?.login.kind === "key" ? first.login.path : "");
  let secret = $state("");
  // svelte-ignore state_referenced_locally
  let group = $state((first ? store.servers.get(first.id)?.group?.id : start) ?? NONE);
  let newName = $state("");
  let newColor = $state(freeColor(store.groups));
  /** Private keys found on this computer; with any, the key is picked from a list. */
  let found = $state.raw<string[]>([]);
  /** The user types the path of a key that is not in the list. */
  let typing = $state(false);
  /** The file window of the operating system is open. */
  let browsing = $state(false);
  /** What to correct, and the id of the field it is about. */
  let error = $state.raw<{ text: string; field?: string } | null>(null);
  let saving = $state(false);

  onMount(async () => {
    found = await api.sshKeys().catch(() => []);
    if (!keyPath && found.length) keyPath = found[0];
  });

  /** Spreads a pasted "ssh me@example.com -p 2222" over the fields it belongs to. */
  function split() {
    if (type !== "sftp") return;
    const parts = parseAddress(host);
    host = parts.host;
    if (parts.port) port = String(parts.port);
    if (parts.user) user = parts.user;
    if (parts.key) [kind, keyPath] = ["key", parts.key];
  }

  function pickKey(event: Event & { currentTarget: HTMLSelectElement }) {
    typing = event.currentTarget.value === NEW;
    keyPath = typing ? "" : event.currentTarget.value;
  }

  async function browse() {
    if (browsing) return;
    browsing = true;
    try {
      const path = await api.browseKey();
      if (path) [keyPath, typing, error] = [path, false, null];
    } catch (e) {
      error = { field: "key", text: `Could not open the file window: ${failure(e).message}.` };
    } finally {
      browsing = false;
    }
  }

  const shownName = () => name.trim() || (type === "sftp" ? host.trim() : bucket.trim() || (type === "s3" && host.trim()) || "Amazon S3");

  function problem(): { text: string; field: string } | null {
    const number = Number(port);
    const shown = shownName();
    if (type === "sftp") {
      const wrong = problemOfServer(number);
      if (wrong) return wrong;
    } else {
      if (type === "s3" && !host.trim()) return { field: "host", text: "Enter the address of the service." };
      if (/[\s/]/.test(bucket.trim())) return { field: "bucket", text: "Enter only the name of the bucket." };
      if (/[^a-z0-9-]/i.test(region.trim())) return { field: "region", text: "The region is a code such as eu-central-1." };
      if (!user.trim()) return { field: "user", text: "Enter the access key ID." };
      if (!secret && !(s3 && user.trim() === first?.user)) return { field: "password", text: "Enter the secret access key." };
    }
    for (const { server: other } of store.servers.values()) {
      if (other.id !== first?.id && other.name === shown) return { field: "name", text: `There is already a server named "${shown}".` };
    }
    if (group === NEW && !newName.trim()) return { field: "group", text: "Enter a name for the new group." };
    if (group === NEW && store.groupNamed(newName.trim())) return { field: "group", text: `There is already a group named "${newName.trim()}".` };
    return null;
  }

  function problemOfServer(number: number): { text: string; field: string } | null {
    if (!host.trim()) return { field: "host", text: "Enter the server address." };
    if (/[\s/@]/.test(host.trim())) return { field: "host", text: "The address is only a server name or an IP, such as example.com." };
    if (!Number.isInteger(number) || number < 1 || number > 65535) return { field: "port", text: "The port must be between 1 and 65535." };
    if (!user.trim()) return { field: "user", text: "Enter the user name." };
    if (kind === "key" && !keyPath.trim()) return { field: "key", text: "Enter the path of the key file." };
    if (kind === "password" && !secret && first?.login.kind !== "password") return { field: "password", text: "Enter the password." };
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
        id: first?.id ?? null, name: shownName(), host: type === "amazon" ? "" : host.trim(), port: type === "sftp" ? Number(port) : 443, user: user.trim(),
        login: type !== "sftp" ? { kind: "s3", region: region.trim(), bucket: bucket.trim() } : kind === "key" ? { kind, path: keyPath.trim() } : { kind: "password" },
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

<Modal width={468} label={first ? "Edit server" : "Add server"} onclose={() => (store.dialog = null)}>
  <form onsubmit={(e) => { e.preventDefault(); void save(true); }} oninput={() => (error = null)} autocomplete="off">
    <h2>{first ? "Edit server" : "Add server"}</h2>
    <label>Type
      <select id="server-type" bind:value={type} onchange={() => { secret = ""; error = null; }}>
        <option value="sftp">SFTP server</option>
        <option value="amazon">Amazon S3</option>
        <option value="s3">Other S3 service</option>
      </select>
    </label>
    {#if type === "sftp"}
    <div class="field">
      <div class="two">
        <!-- svelte-ignore a11y_autofocus -->
        <label class="grow">Server address<input id="server-host" bind:value={host} placeholder="example.com or ssh me@example.com" spellcheck="false" autofocus
          aria-invalid={error?.field === "host"} onblur={split} onpaste={() => setTimeout(split)} /></label>
        <label class="port">Port<input id="server-port" bind:value={port} inputmode="numeric" aria-invalid={error?.field === "port"} /></label>
      </div>
      {@render wrong("host")}{@render wrong("port")}
    </div>
    <div class="field">
      <div class="two">
        <label class="grow">Name in the list<input id="server-name" bind:value={name} placeholder="The address if left empty" aria-invalid={error?.field === "name"} /></label>
        <label class="grow">User name<input id="server-user" bind:value={user} spellcheck="false" aria-invalid={error?.field === "user"} /></label>
      </div>
      {@render wrong("name")}{@render wrong("user")}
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
        {#if found.length && !typing}
          <label class="grow">Key file
            <select id="server-key" title={keyPath} value={keyPath} onchange={pickKey}>
              {#each found.includes(keyPath) || !keyPath ? found : [keyPath, ...found] as path (path)}<option value={path}>{path}</option>{/each}
              <option value={NEW}>Another file</option>
            </select>
          </label>
        {:else}
          <!-- svelte-ignore a11y_autofocus -->
          <label class="grow">Key file<input id="server-key" bind:value={keyPath} placeholder="~/.ssh/id_ed25519" spellcheck="false" aria-invalid={error?.field === "key"} autofocus={typing} /></label>
        {/if}
          <button type="button" class="secondary" disabled={browsing} onclick={browse}>Browse</button>
        </div>
        {@render wrong("key")}
      </div>
      <label>Key passphrase<input type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "key" ? "Leave empty to keep it" : "Leave empty if there is none"} /></label>
    {:else}
      <div class="field">
        <label>Password<input id="server-password" type="password" bind:value={secret} autocomplete="new-password" placeholder={first?.login.kind === "password" ? "Leave empty to keep it" : ""} aria-invalid={error?.field === "password"} /></label>
        {@render wrong("password")}
        <small>Kept in the secure vault of the operating system.</small>
      </div>
    {/if}
    {:else}
      {#if type === "s3"}
        <div class="field">
          <label>Service address<input id="server-host" bind:value={host} placeholder="https://s3.example.com" spellcheck="false" aria-invalid={error?.field === "host"} /></label>
          {@render wrong("host")}
        </div>
      {/if}
      <div class="field">
        <div class="two">
          <label class="grow">Bucket<input id="server-bucket" bind:value={bucket} placeholder="All buckets if left empty" spellcheck="false" aria-invalid={error?.field === "bucket"} /></label>
          <label class="grow">Region (optional)<input id="server-region" bind:value={region} placeholder={type === "amazon" ? "Found automatically" : "us-east-1 if left empty"} spellcheck="false" aria-invalid={error?.field === "region"} /></label>
        </div>
        {@render wrong("bucket")}{@render wrong("region")}
      </div>
      <div class="field">
        <label>Name in the list<input id="server-name" bind:value={name} placeholder="The bucket if left empty" aria-invalid={error?.field === "name"} /></label>
        {@render wrong("name")}
      </div>
      <div class="field">
        <label>Access key ID<input id="server-user" bind:value={user} spellcheck="false" aria-invalid={error?.field === "user"} /></label>
        {@render wrong("user")}
      </div>
      <div class="field">
        <label>Secret access key<input id="server-password" type="password" bind:value={secret} autocomplete="new-password" placeholder={s3 ? "Leave empty to keep it" : ""} aria-invalid={error?.field === "password"} /></label>
        {@render wrong("password")}
        <small>Kept in the secure vault of the operating system.</small>
      </div>
    {/if}
    <label>Group (optional)
      <select id="server-groups" bind:value={group}>
        <option value={NONE}>No group</option>
        {#each store.groups as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
        <option value={NEW}>Create a new group</option>
      </select>
    </label>
    {#if group === NEW}
      <div class="field">
        <div class="two">
          <label class="grow">Name of the new group<input id="server-group" bind:value={newName} aria-invalid={error?.field === "group"} /></label>
          <div class="field color"><span>Group color</span><ColorPicker bind:value={newColor} /></div>
        </div>
        {@render wrong("group")}
      </div>
    {/if}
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
  .two { display: flex; gap: 12px; align-items: flex-end; }
  label, .field { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .grow { flex: 1; }
  .port { width: 84px; }
  input, select { width: 100%; height: 36px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  input::placeholder { color: var(--mute); }
  input[aria-invalid="true"] { border-color: var(--danger); }
  small { font-size: 12px; color: var(--soft); }
  .switch { grid-template-columns: 1fr 1fr; }
  .color :global(.colors) { gap: 0; height: 36px; align-items: center; }
  output { color: var(--danger); }
  /* The buttons stay in view when a small window makes the form scroll. */
  .acts { position: sticky; bottom: -20px; display: flex; gap: 8px; margin: -2px 0 -20px; padding: 8px 0 20px; background: var(--bar); }
  .cancel { height: 36px; padding: 0 14px; border-radius: 6px; margin-right: auto; }
</style>
