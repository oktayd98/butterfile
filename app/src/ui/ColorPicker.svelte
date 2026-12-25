<script lang="ts">
  import { colors } from "../lib/colors";

  let { value = $bindable() }: { value: string } = $props();
</script>

<div class="colors" role="radiogroup" aria-label="Group color">
  {#each Object.entries(colors) as [key, color] (key)}
    <label title={color.label} style:--dot={color.line}><input type="radio" bind:group={value} value={key} aria-label={color.label} /></label>
  {/each}
</div>

<style>
  .colors { display: flex; gap: 6px; }
  label { position: relative; width: 32px; height: 32px; border-radius: 7px; }
  input { appearance: none; position: absolute; inset: 0; margin: 0; border-radius: 7px; border: 2px solid transparent; }
  input::after { content: ""; position: absolute; inset: 4px; border-radius: 4px; background: var(--dot); }
  input:hover { border-color: var(--frame); }
  input:checked { border-color: var(--ink); }
</style>
