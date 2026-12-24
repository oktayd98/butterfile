<script lang="ts">
  let { folder = false, onLight = false }: { folder?: boolean; onLight?: boolean } = $props();
</script>

<svg width="18" height="18" viewBox="0 0 16 16" aria-hidden="true">
  {#if folder}
    <path d="M1.5 3.5h4.7l1.5 1.7h6.8v8.3h-13z" fill="#bd8b3c" />
    <path d="M1.5 6.3h13v7.2h-13z" fill="#e9b95f" />
  {:else}
    <path d="M3 1.5h6.5L13 5v9.5H3z" fill={onLight ? '#6d707a' : '#d9dbe1'} />
    <path d="M9.5 1.5V5H13z" fill={onLight ? '#3d4049' : '#9ea1ab'} />
  {/if}
</svg>

<style>
  svg {
    flex: none;
  }
</style>
