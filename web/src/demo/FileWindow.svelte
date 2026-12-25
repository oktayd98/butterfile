<script lang="ts">
  import picture from '../assets/harbor.webp';
  import { untrack } from 'svelte';
  import { size, type File } from './files';
  import { highlight } from './highlight';
  import Icon from './Icon.svelte';

  interface Props {
    file: File;
    path: string;
    /** Text that is typed but not saved yet, when the window opens. */
    draft?: string;
    onsave?: (text: string) => void;
    /** Without it the window has no working close button. */
    onclose?: () => void;
  }

  let { file, path, draft, onsave, onclose }: Props = $props();
  let text = $state(untrack(() => draft ?? file.text ?? ''));
  const dirty = $derived(file.text !== undefined && text !== file.text);
  const lines = $derived(text.split('\n').length);

  function save() {
    if (dirty) onsave?.(text);
  }

  function key(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
      event.preventDefault();
      save();
    }
  }
</script>

<div class="app-ui file-window" role="group" aria-label={file.name}>
  <div class="title">
    <span class="mac" aria-hidden="true"><i></i><i></i><i></i></span>
    <strong>{file.name}</strong>
    {#if onclose}
      <button class="flat" aria-label="Close {file.name}" onclick={onclose}>
        <Icon name="close" />
      </button>
    {:else}
      <span class="buttons" aria-hidden="true">
        <Icon name="minimize" size={14} /><Icon name="maximize" size={14} /><Icon name="close" />
      </span>
    {/if}
  </div>
  {#if file.text !== undefined}
    <div class="editor">
      <div class="numbers" aria-hidden="true">
        {#each { length: lines }, i (i)}<span>{i + 1}</span>{/each}
      </div>
      <div class="code">
        <pre aria-hidden="true">{#each highlight(text) as piece, i (i)}<span class={piece.kind}
              >{piece.text}</span
            >{/each}{'\n'}</pre>
        <textarea
          aria-label="Text of {file.name}"
          autocapitalize="off"
          spellcheck="false"
          bind:value={text}
          onkeydown={key}></textarea>
      </div>
    </div>
  {:else if file.picture}
    <div class="picture">
      <img
        src={picture.src}
        alt="Drawing of sailing boats in a harbor at dusk"
        width="960"
        height="600"
      />
    </div>
  {:else}
    <div class="none">This file is not part of the demo.</div>
  {/if}
  <div class="foot">
    <span class="path">{path}</span>
    {#if dirty}
      <span>Not saved</span><button class="save" onclick={save}>Save</button>
    {:else}
      <span>{file.picture ? `960 × 600, ${size(file.size)}` : size(file.size)}</span>
    {/if}
  </div>
</div>

<style>
  .file-window {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow: hidden;
    border-radius: 8px;
    box-shadow:
      0 0 0 1px var(--line),
      0 24px 60px -12px rgb(0 0 0 / 0.55);
  }
  .title {
    display: flex;
    align-items: center;
    flex: none;
    height: 36px;
    padding-left: 14px;
    background: var(--deep);
  }
  strong {
    font-weight: 600;
  }
  .title button {
    display: grid;
    place-items: center;
    width: 44px;
    height: 36px;
    margin-left: auto;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 24px;
    margin-left: auto;
    padding-right: 14px;
    color: var(--text);
  }
  .mac {
    display: none;
    gap: 8px;
    margin-right: 14px;
  }
  .mac i {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #ff5f57;
  }
  .mac i:nth-child(2) {
    background: #febc2e;
  }
  .mac i:nth-child(3) {
    background: #28c840;
  }
  :global(html[data-system='mac']) .mac {
    display: flex;
  }
  :global(html[data-system='mac']) .buttons {
    display: none;
  }
  .editor {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .numbers,
  pre,
  textarea {
    font:
      13px/1.6 'JetBrains Mono Variable',
      monospace;
  }
  .numbers {
    flex: none;
    width: 46px;
    padding: 8px 12px 8px 0;
    color: var(--dim);
    text-align: right;
  }
  .numbers span {
    display: block;
  }
  .code {
    position: relative;
    flex: 1 0 auto;
    height: fit-content;
    min-height: 100%;
  }
  pre,
  textarea {
    margin: 0;
    padding: 8px 14px 8px 4px;
    white-space: pre;
    tab-size: 4;
  }
  /* The text field lies over the colored text and shows only its cursor and selection. */
  textarea {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border: 0;
    background: none;
    color: transparent;
    caret-color: var(--ink);
    resize: none;
  }
  textarea:focus-visible {
    outline: 0 !important;
  }
  textarea::selection {
    background: rgb(124 188 255 / 0.3);
  }
  .comment {
    color: var(--code-comment);
  }
  .string {
    color: var(--code-string);
  }
  .word {
    color: var(--code-word);
  }
  .value {
    color: var(--code-value);
  }
  .picture {
    display: grid;
    flex: 1;
    min-height: 0;
    padding: 12px;
  }
  .picture img {
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
  }
  .none {
    display: grid;
    flex: 1;
    place-items: center;
    padding: 24px;
    color: var(--mute);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 14px;
    flex: none;
    height: 30px;
    padding: 0 14px;
    border-top: 1px solid var(--line);
    color: var(--soft);
    font-size: 12px;
    white-space: nowrap;
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .save {
    height: 22px;
    padding: 0 10px !important;
    border-radius: 4px;
    background: var(--button) !important;
    color: var(--ink) !important;
  }
</style>
