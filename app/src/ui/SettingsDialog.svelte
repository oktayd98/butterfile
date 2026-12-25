<script lang="ts">
  import { onMount } from "svelte";
  import { api, failure, type Theme } from "../lib/api";
  import { size } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let version = $state("");
  let automatic = $state(true);
  let theme = $state<Theme>("dark");
  const themes = { system: "Same as the system", light: "Light", dark: "Dark" };
  let error = $state("");
  const update = $derived(store.update);
  const busy = $derived(update.kind === "checking" || update.kind === "downloading");
  const status = $derived.by(() => {
    switch (update.kind) {
      case "unknown": return "";
      case "checking": return "Looking for a new version…";
      case "upToDate": return "This is the latest version.";
      case "downloading": return `Downloading version ${update.version}: ${size(update.done)}${update.total ? ` of ${size(update.total)}` : ""}`;
      case "ready": return `Version ${update.version} is ready. ${automatic ? "It is installed when you close Butterfile." : "It is installed when you restart to update."}`;
      case "failed": return `Could not get the update: ${update.message}`;
    }
  });

  onMount(async () => {
    theme = await api.theme();
    const state = await api.updateState();
    ({ version, automatic } = state);
    store.update = state.phase;
  });

  async function paint(next: Theme) {
    error = "";
    try {
      await api.setTheme(next);
      theme = next;
    } catch (e) {
      error = `Could not save: ${failure(e).message}`;
    }
  }

  async function toggle(event: Event & { currentTarget: HTMLInputElement }) {
    const box = event.currentTarget;
    error = "";
    try {
      await api.setAutomaticUpdates(box.checked);
      automatic = box.checked;
    } catch (e) {
      box.checked = automatic;
      error = `Could not save: ${failure(e).message}`;
    }
  }
</script>

<Modal width={460} label="Settings" onclose={() => (store.settings = false)}>
  <h2>Settings</h2>
  <div class="theme" role="group" aria-label="Theme"><strong>Theme</strong>
    <div class="switch">
      {#each Object.entries(themes) as [key, label] (key)}
        <button class={{ on: theme === key }} aria-pressed={theme === key} onclick={() => paint(key as Theme)}>{label}</button>
      {/each}
    </div>
  </div>
  <label><input type="checkbox" checked={automatic} onchange={toggle} /><span>
    <strong>Install updates automatically</strong>
    <small>New versions are downloaded from GitHub in the background and installed when you close Butterfile.</small>
  </span></label>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="version">
    <div><strong>Butterfile {version}</strong><output>{status}</output></div>
    {#if update.kind === "ready"}<button class="secondary" onclick={() => { store.settings = false; void store.restartToUpdate(); }}>Restart to update</button>
    {:else}<button class="secondary" disabled={busy} onclick={() => void api.checkForUpdates()}>Check now</button>{/if}
  </div>
  <div class="acts"><button class="primary" onclick={() => (store.settings = false)}>Done</button></div>
</Modal>

<style>
  h2 { margin: 0 0 16px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  .theme { margin-bottom: 18px; padding-bottom: 18px; border-bottom: 1px solid var(--line); }
  .switch { grid-template-columns: 1.5fr 1fr 1fr; margin-top: 8px; }
  label { display: flex; gap: 11px; }
  label input { flex: none; width: 16px; height: 16px; margin: 2px 0 0; accent-color: var(--ink); }
  strong { display: block; font-size: 14px; font-weight: 600; }
  small, output { display: block; margin-top: 2px; font-size: 13px; line-height: 1.45; color: var(--text); overflow-wrap: anywhere; }
  .version { display: flex; align-items: center; gap: 16px; margin-top: 18px; padding-top: 16px; border-top: 1px solid var(--line); }
  .version div { flex: 1; min-width: 0; }
  .version button { flex: none; }
  .error { margin: 10px 0 0; color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; margin-top: 20px; }
</style>
