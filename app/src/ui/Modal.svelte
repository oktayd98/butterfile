<script lang="ts">
  import { onMount, type Snippet } from "svelte";

  let { width, label, onclose, children }: { width: number; label: string; onclose: () => void; children: Snippet } = $props();
  let dialog: HTMLDialogElement;
  onMount(() => {
    const before = document.activeElement;
    dialog.showModal();
    // The browser gives the focus back only when a dialog is closed, not when it is removed.
    return () => before instanceof HTMLElement && before.focus({ preventScroll: true });
  });
</script>

<!-- Escape fires `cancel`; the state closes the dialog. -->
<dialog bind:this={dialog} aria-label={label} style:width="{width}px" oncancel={(e) => { e.preventDefault(); onclose(); }}>
  {@render children()}
</dialog>

<style>
  dialog { padding: 22px 24px 20px; border: 1px solid #474a53; border-radius: 10px; background: var(--bar); color: var(--ink); box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55); }
  dialog::backdrop { background: rgba(10, 11, 13, 0.66); }
</style>
