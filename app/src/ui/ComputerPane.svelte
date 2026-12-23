<script lang="ts">
  import { COMPUTER } from "../lib/format";
  import { store } from "../lib/state.svelte";
  import FileList from "./FileList.svelte";
  import Icon from "./Icon.svelte";

  const pane = store.computer;
</script>

<div class="pane">
  <div class="where">
    <button class="h up" onclick={pane.up} disabled={!pane.path} aria-label="Üst klasör" title="Üst klasör"><Icon name="up" size={14} /></button>
    <button class="h" onclick={() => pane.go("")}>{COMPUTER}</button>
    {#if pane.path}<Icon name="chevron" size={12} /><span title={pane.path}>{pane.title(pane.path)}</span>{/if}
  </div>
  <FileList {pane} />
</div>

<style>
  .pane { width: 310px; flex: none; display: flex; flex-direction: column; border-right: 1px solid var(--line); }
  .where { display: flex; align-items: center; gap: 2px; height: 34px; flex: none; padding: 0 12px 0 8px; white-space: nowrap; }
  .where button { height: 26px; padding: 0 7px; border-radius: 4px; }
  .where .up { width: 26px; padding: 0; display: grid; place-items: center; }
  .where span { padding: 0 7px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; }
</style>
