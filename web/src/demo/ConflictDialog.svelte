<script lang="ts">
  import { size, type File } from './files';

  export interface Conflict {
    added: File;
    there: File;
  }

  interface Props {
    conflicts: Conflict[];
    /** `newer` is offered only when there are several files. */
    onanswer: (decision: 'overwrite' | 'newer' | 'skip' | 'later') => void;
  }

  let { conflicts, onanswer }: Props = $props();
  const one = $derived(conflicts.length === 1);
</script>

{#snippet version(own: File, other: File)}
  <td>
    {size(own.size)}<br />
    <span class={{ newer: own.modified > other.modified }}>
      {own.modified}{own.modified > other.modified ? ', newer' : ''}
    </span>
  </td>
{/snippet}

<div class="dialog" role="group" aria-label="Files already exist">
  <h3>{one ? '1 file already exists there' : `${conflicts.length} files already exist there`}</h3>
  <p>Nothing has been uploaded yet. An overwritten file cannot be brought back.</p>
  <div class="files">
    <table>
      <thead><tr><th>File</th><th>New</th><th>Already there</th></tr></thead>
      <tbody>
        {#each conflicts as { added, there } (added.name)}
          <tr>
            <td>{added.name}</td>
            {@render version(added, there)}
            {@render version(there, added)}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="actions">
    <button class="secondary danger" onclick={() => onanswer('overwrite')}>
      {one ? 'Overwrite' : 'Overwrite all'}
    </button>
    {#if !one}
      <button class="secondary" onclick={() => onanswer('newer')}>
        Overwrite older files only
      </button>
    {/if}
    <button class="secondary" onclick={() => onanswer('skip')}>
      {one ? 'Skip' : 'Skip these files'}
    </button>
    <button class="primary" onclick={() => onanswer('later')}>Decide later</button>
  </div>
</div>

<style>
  .files {
    margin-top: 14px;
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    padding: 7px 12px;
    text-align: left;
    font-weight: 600;
    color: var(--soft);
  }
  td {
    padding: 7px 12px;
    border-top: 1px solid var(--line);
    vertical-align: top;
  }
  td span {
    color: var(--soft);
  }
  td .newer {
    color: var(--ink);
    font-weight: 600;
  }
  @container (max-width: 520px) {
    th,
    td {
      padding-inline: 8px;
    }
  }
</style>
