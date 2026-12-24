<script lang="ts">
  type Answer = 'waiting' | 'overwritten' | 'canceled';

  const messages: Record<Answer, string> = {
    waiting: '“app.css” already exists in assets.',
    overwritten: 'app.css was replaced.',
    canceled: 'Canceled. The old file is still there.',
  };

  let answer = $state<Answer>('waiting');
</script>

<div class="question">
  <output>{messages[answer]}</output>
  {#if answer === 'waiting'}
    <button onclick={() => (answer = 'overwritten')}>Overwrite</button>
    <button onclick={() => (answer = 'canceled')}>Cancel</button>
  {:else}
    <button onclick={() => (answer = 'waiting')}>Show again</button>
  {/if}
</div>

<style>
  .question {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 8px 18px;
    border-radius: 10px;
    background: var(--white);
    color: var(--panel);
    font-size: 15px;
  }

  output {
    flex: 1;
    min-width: 170px;
  }

  button {
    height: 44px;
    padding: 0 14px;
    border-radius: 7px;
    background: #d3d4da;
    font-weight: 600;
  }
</style>
