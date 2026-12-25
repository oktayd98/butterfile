<script lang="ts">
  import { failure, type Group } from "../lib/api";
  import { colorOf, freeColor } from "../lib/colors";
  import { store } from "../lib/state.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import Modal from "./Modal.svelte";

  /** `group`: null makes a new one. `server` is put into the group unless the user takes it out. */
  let { group, server }: { group: Group | null; server?: string } = $props();

  // The dialog is rebuilt each time it opens; initial values are read once on purpose.
  // svelte-ignore state_referenced_locally
  const first = group;
  let name = $state(first?.name ?? "");
  let color = $state(first?.color ?? freeColor(store.groups));
  // svelte-ignore state_referenced_locally
  let members = $state([...(first?.servers.map((s) => s.id) ?? []), ...(server ? [server] : [])]);
  let error = $state("");
  let saving = $state(false);
  // svelte-ignore non_reactive_update
  let field: HTMLInputElement;

  /** The members first, then the servers that are free, then those of other groups. */
  const place = (of: Group | null) => (of?.id === first?.id && of ? 0 : of ? 2 : 1);
  const servers = [...store.servers.values()].sort((a, b) => place(a.group) - place(b.group));
  const title = first ? "Edit group" : "New group";

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    const wanted = name.trim();
    if (!wanted) error = "Enter a name for the group.";
    else if (store.groupNamed(wanted, first?.id)) error = `There is already a group named "${wanted}".`;
    if (error) return field.focus();
    saving = true;
    try {
      await store.saveGroup(first?.id ?? null, wanted, color, $state.snapshot(members));
    } catch (e) {
      error = `Could not save: ${failure(e).message}.`;
      saving = false;
    }
  }
</script>

<Modal width={440} label={title} onclose={() => !saving && (store.grouping = null)}>
  <form onsubmit={save} oninput={() => (error = "")} autocomplete="off">
    <h2>{title}</h2>
    <!-- svelte-ignore a11y_autofocus -->
    <label class="field">Name<input class="text" bind:this={field} bind:value={name} placeholder="For example Production" aria-invalid={!!error} spellcheck="false" autofocus /></label>
    <div class="field"><span>Color</span><ColorPicker bind:value={color} />
      <small>Tabs, the address bar and the terminal of these servers use this color.</small></div>
    {#if servers.length}
      <fieldset class="field">
        <legend>Servers in this group</legend>
        <div class="servers">
          {#each servers as { server: s, group: now } (s.id)}
            <label class="h"><input type="checkbox" bind:group={members} value={s.id} /><span class="name">{s.name}</span>
              {#if now && now.id !== first?.id}<small><i style:background={colorOf(now.color).line}></i>{now.name}</small>{/if}
            </label>
          {/each}
        </div>
      </fieldset>
    {/if}
    {#if error}<output role="alert">{error}</output>{/if}
    <div class="acts">
      <button type="button" class="secondary" disabled={saving} onclick={() => (store.grouping = null)}>Cancel</button>
      <button type="submit" class="primary" disabled={saving}>{first ? "Save" : "Create group"}</button>
    </div>
  </form>
</Modal>

<style>
  form { display: flex; flex-direction: column; gap: 16px; }
  h2 { margin: 0; font-size: 20px; line-height: 1.25; font-weight: 600; }
  .field { display: flex; flex-direction: column; gap: 6px; min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; margin-bottom: 6px; }
  .text { width: 100%; height: 36px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  .text::placeholder { color: var(--mute); }
  small { font-size: 12px; color: var(--soft); }
  .servers { max-height: 188px; overflow-y: auto; padding: 4px; border: 1px solid var(--frame); border-radius: 6px; background: var(--bg); }
  .servers label { display: flex; align-items: center; gap: 10px; height: 30px; padding: 0 8px; border-radius: 5px; }
  .servers input { flex: none; width: 16px; height: 16px; margin: 0; accent-color: var(--check); }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .servers small { display: flex; align-items: center; gap: 6px; max-width: 45%; overflow: hidden; white-space: nowrap; }
  i { width: 8px; height: 8px; flex: none; border-radius: 2px; }
  output { color: var(--danger); overflow-wrap: anywhere; }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 4px; }
</style>
