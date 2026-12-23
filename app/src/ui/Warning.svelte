<script lang="ts">
  let { size }: { size: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 16 16" role="img" aria-label="Warning">
  <path d="M8 1.8L15 14H1z" fill="#e8c46a" />
  <path d="M8 6v4M8 12v.1" stroke="#1e1f23" stroke-width="1.6" stroke-linecap="round" />
</svg>
