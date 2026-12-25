<script lang="ts">
  import { onMount } from "svelte";
  import { api, type LoginQuestion } from "../lib/api";
  import { store } from "../lib/state.svelte";
  import Modal from "./Modal.svelte";

  let { asked }: { asked: LoginQuestion } = $props();
  let form: HTMLFormElement;
  onMount(() => form.querySelector("input")?.focus());

  // The dialog goes away when the app says that the question is closed.
  function submit(event: SubmitEvent) {
    event.preventDefault();
    void api.answerLogin(asked.question, [...form.querySelectorAll("input")].map((input) => input.value));
  }
  const cancel = () => void api.answerLogin(asked.question, null);
</script>

<Modal width={420} label="Log in" onclose={cancel}>
  <form bind:this={form} onsubmit={submit}>
    <h2>Log in to {store.name(asked.server)}</h2>
    {#if asked.title}<p>{asked.title}</p>{/if}
    {#if asked.instructions}<p>{asked.instructions}</p>{/if}
    {#each asked.prompts as prompt}
      <label><span>{prompt.text.trim() || "Answer"}</span>
        <input type={prompt.echo ? "text" : "password"} spellcheck="false" autocomplete="off" /></label>
    {/each}
    <p class="hint">The server asks this. The answer is not saved.</p>
    <div class="acts">
      <button type="button" class="secondary" onclick={cancel}>Cancel</button>
      <button type="submit" class="primary">Log in</button>
    </div>
  </form>
</Modal>

<style>
  h2 { margin: 0 0 12px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0 0 12px; font-size: 14px; line-height: 1.5; color: var(--text); white-space: pre-line; overflow-wrap: anywhere; }
  label { display: block; margin-bottom: 12px; }
  label span { display: block; margin-bottom: 6px; overflow-wrap: anywhere; }
  input { width: 100%; height: 36px; padding: 0 11px; border: 1px solid var(--edge); border-radius: 6px; background: var(--bg); color: var(--ink); font: inherit; }
  .hint { margin: 0; font-size: 13px; color: var(--soft); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
