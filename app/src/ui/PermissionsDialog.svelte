<script lang="ts">
  import { onMount } from "svelte";
  import { api, failure } from "../lib/api";
  import { items } from "../lib/format";
  import { store, type Tab } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { tab, path, names, folders }: { tab: Tab; path: string; names: string[]; folders: number } = $props();
  const WHO = [["Owner", 6], ["Group", 3], ["Others", 0]] as const;
  const WHAT = [["Read", 2], ["Write", 1], ["Execute", 0]] as const;
  const SPECIAL = [["setuid", 0o4000], ["setgid", 0o2000], ["sticky", 0o1000]] as const;
  const ALL = 0o7777;
  const bit = (shift: number, at: number) => 1 << (shift + at);

  /** Bits that are on and off after the change. A bit in neither differs between the items and stays as it is. */
  let on = $state(0);
  let off = $state(0);
  let before = { on: 0, off: 0 };
  let octal = $state("");
  let ready = $state(false);
  let saving = $state(false);
  let error = $state("");

  const valid = $derived(octal === "" || /^[0-7]{3,4}$/.test(octal));
  const special = $derived(SPECIAL.filter(([, bit]) => on & bit).map(([name]) => name));
  const changed = $derived(on !== before.on || off !== before.off);

  /** The three digits everybody knows; a fourth one in front only if it says something. */
  function write() {
    const digits = on > 0o777 ? 4 : 3;
    const mixed = ((on | off) & 0o777) !== 0o777;
    octal = mixed ? "" : on.toString(8).padStart(digits, "0");
  }

  onMount(async () => {
    try {
      const modes = await api.readPermissions(tab.server, path, names);
      on = modes.reduce((all, mode) => all & mode, ALL);
      off = modes.reduce((all, mode) => all & ~mode, ALL);
      before = { on, off };
      ready = true;
      write();
    } catch (e) {
      error = `The permissions could not be read: ${failure(e).message}.`;
    }
  });

  function tick(bit: number, checked: boolean) {
    on = checked ? on | bit : on & ~bit;
    off = checked ? off & ~bit : off | bit;
    write();
  }
  function typed() {
    if (!/^[0-7]{3,4}$/.test(octal)) return;
    // Three digits say nothing about the special bits.
    const covered = octal.length === 4 ? ALL : 0o777;
    const mode = parseInt(octal, 8);
    on = (on & ~covered) | mode;
    off = (off & ~covered) | (covered & ~mode);
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (saving || !changed || !valid) return;
    saving = true;
    error = "";
    try {
      await store.applyPermissions(on, off);
    } catch (e) {
      error = `That did not work: ${failure(e).message}.`;
      saving = false;
    }
  }
  const close = () => !saving && (store.permitting = null);
</script>

<Modal width={420} label="Permissions" onclose={close}>
  <form onsubmit={save}>
    <h2>Permissions</h2>
    <p>{names.length === 1 ? names[0] : items(names.length)}</p>
    <table>
      <thead><tr><td></td>{#each WHAT as [what] (what)}<th scope="col">{what}</th>{/each}</tr></thead>
      <tbody>
        {#each WHO as [who, shift] (who)}
          <tr>
            <th scope="row">{who}</th>
            {#each WHAT as [what, at] (what)}
              <td><input type="checkbox" aria-label="{who}: {what}" disabled={!ready || saving} checked={!!(on & bit(shift, at))} indeterminate={ready && !((on | off) & bit(shift, at))}
                onchange={(e) => tick(bit(shift, at), e.currentTarget.checked)} /></td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
    <label>As a number <input class="octal" bind:value={octal} oninput={typed} disabled={!ready || saving} maxlength="4" inputmode="numeric"
      placeholder={ready ? "Mixed" : ""} spellcheck="false" autocomplete="off" aria-invalid={!valid} /></label>
    {#if !valid}<output>Use three or four digits from 0 to 7, such as 644.</output>{/if}
    {#if special.length}<p class="note">Also set: {special.join(", ")}.</p>{/if}
    {#if folders}<p class="note">{names.length === 1 ? "What is inside the folder does not change." : "What is inside the folders does not change."}</p>{/if}
    {#if error}<output>{error}</output>{/if}
    <div class="acts">
      <button type="button" class="secondary" disabled={saving} onclick={close}>Cancel</button>
      <button type="submit" class="primary" disabled={!ready || saving || !changed || !valid}>{saving ? "Changing…" : "Change"}</button>
    </div>
  </form>
</Modal>

<style>
  h2 { margin: 0 0 4px; font-size: 20px; line-height: 1.25; font-weight: 600; }
  p { margin: 0; color: var(--text); overflow-wrap: anywhere; }
  table { width: 100%; margin: 14px 0; border-collapse: collapse; table-layout: fixed; }
  th { height: 34px; padding: 0; font-weight: 400; color: var(--soft); }
  tbody th { text-align: left; color: var(--ink); }
  td { padding: 0; text-align: center; border-top: 1px solid var(--line); }
  tbody th { border-top: 1px solid var(--line); }
  thead td { border: 0; }
  [type="checkbox"] { width: 16px; height: 16px; margin: 0; vertical-align: middle; accent-color: var(--text); }
  label { display: flex; align-items: center; justify-content: space-between; }
  .octal { width: 100px; height: 34px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: 14px var(--mono); }
  .note { margin-top: 14px; }
  output { display: block; margin-top: 10px; color: var(--danger); overflow-wrap: anywhere; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
