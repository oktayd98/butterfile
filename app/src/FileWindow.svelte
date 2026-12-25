<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount, tick } from "svelte";
  import { failure, file } from "./lib/api";
  import type { Editor } from "./lib/editor";
  import { last, size } from "./lib/format";
  import { MAC, keys, mod } from "./lib/keys";
  import Modal from "./ui/Modal.svelte";
  import Warning from "./ui/Warning.svelte";

  const page = getCurrentWebviewWindow();
  let info = $state.raw<Awaited<ReturnType<typeof file.info>> | null>(null);
  let phase = $state<"opening" | "shown" | "failed">("opening");
  let error = $state("");
  let canRetry = $state(true);
  let detail = $state("");
  let readOnly = $state(false);
  let actual = $state(false);
  let source = $state("");

  let dirty = $state(false);
  let saving = $state(false);
  let problem = $state("");
  let dialog = $state<"close" | "changed" | null>(null);
  let changed = $state("");
  /** The window closes as soon as the changes are saved. */
  let closing = false;
  let box = $state<HTMLElement>();
  let editor: Editor | undefined;

  const name = $derived(info ? last(info.path) : "");

  onMount(() => {
    const stop = page.listen("ask-close", () => { if (!dialog) dialog = "close"; });
    void open();
    return () => { void stop.then((off) => off()); editor?.destroy(); };
  });

  function fail(message: string, retry = true) {
    phase = "failed";
    error = message;
    canRetry = retry;
  }

  async function open() {
    phase = "opening";
    try {
      info ??= await file.info();
      if (info.kind !== "text") {
        detail = size(await file.size());
        // A new address, or a failed picture would not be asked for again.
        source = `${convertFileSrc("file", "remote")}?${Date.now()}`;
        phase = "shown";
        return;
      }
      const [bytes, { Editor, decode }] = await Promise.all([file.read(), import("./lib/editor")]);
      const content = decode(bytes);
      if (!content) return fail("This is not a text, picture, video or sound file, so it cannot be shown here. You can download it from the file list.", false);
      readOnly = !content.editable;
      phase = "shown";
      await tick();
      editor = new Editor(box!, name, content, mark);
    } catch (e) {
      fail(`Could not open the file: ${failure(e).message}.`);
    }
  }

  function mark(now: boolean) {
    if (now === dirty) return;
    dirty = now;
    void file.mark(now);
  }

  async function save(overwrite = false) {
    if (!editor || saving || (!dirty && !overwrite)) return;
    saving = true;
    problem = "";
    dialog = null;
    const { bytes, saved } = editor.take();
    try {
      await file.write(bytes, overwrite);
      const newer = saved();
      mark(newer);
      if ((closing || dialog === "close") && !newer) return void file.close();
      stay();
    } catch (e) {
      const failed = failure(e);
      if (failed.code === "changed") {
        changed = failed.message;
        dialog = "changed";
      } else {
        problem = `Could not save: ${failed.message}. Your changes are still here.`;
        stay();
      }
    } finally {
      saving = false;
    }
  }

  /** The window stays open. */
  function stay() {
    if (dialog === "close" && saving) return;
    dialog = null;
    closing = false;
    void file.keep();
    editor?.focus();
  }

  function shortcut(event: KeyboardEvent) {
    if (!mod(event) || event.altKey || event.shiftKey) return;
    const key = event.key.toLowerCase();
    if (key === "s") { if (!dialog) void save(); }
    else if (key === "w" && !MAC) void page.close();
    // These would reload or print the page.
    else if (key !== "r" && key !== "p") return;
    event.preventDefault();
  }
</script>

<!-- The menu of the system is in its own language, so the editor has none. -->
<svelte:window onkeydown={shortcut} oncontextmenu={(e) => !(e.target as Element).closest("input") && e.preventDefault()} />

<div class="window">
  {#if phase === "failed"}
    <section><Warning size={40} /><p role="alert">{error}</p>{#if canRetry}<button class="primary" onclick={open}>Try again</button>{/if}</section>
  {:else if phase === "opening"}
    <section class="opening"><p>Opening…</p></section>
  {:else if info?.kind === "text"}
    {#if readOnly}<div class="note" role="status">This file is not stored as UTF-8. You can read it here, but not change it.</div>{/if}
    <div class="text" bind:this={box}></div>
  {:else if info?.kind === "image"}
    <button class={["image", { actual }]} onclick={() => (actual = !actual)} aria-label={actual ? "Fit to the window" : "Show in actual size"}>
      <img src={source} alt={name} onerror={() => fail("This picture cannot be shown.")}
        onload={(e) => { const { naturalWidth: w, naturalHeight: h } = e.currentTarget as HTMLImageElement; if (w) detail = `${w} × ${h}, ${detail.split(", ").at(-1)}`; }} />
    </button>
  {:else}
    <!-- svelte-ignore a11y_media_has_caption -->
    <!-- What is switched off sits in a menu that the system shows in its own language. -->
    <video src={source} controls controlslist="nodownload noplaybackrate" disablepictureinpicture onerror={() => fail("This file cannot be played here. Its format may not be supported by your system, or the connection was lost.")}></video>
  {/if}
  {#if problem}<div class="note bad" role="alert"><span>{problem}</span><button class="secondary" onclick={() => save()}>Try again</button></div>{/if}
  <footer>
    <span class="path" title={info?.path}>{info ? `${info.server}: ${info.path}` : ""}</span>
    {#if saving}<span role="status">Saving…</span>
    {:else if dirty}<span>Not saved</span><button onclick={() => save()} title={keys("Save (Ctrl+S)")}>Save</button>
    {:else}<span>{phase === "shown" ? detail : ""}</span>{/if}
  </footer>
</div>

{#if dialog === "close"}
  <Modal width={440} label="Save changes?" onclose={stay}>
    <h2>Save changes to "{name}"?</h2>
    <p>If you do not save, your changes are lost.</p>
    <div class="acts">
      <button class="secondary danger" onclick={() => file.close()}>Don't save</button>
      <button class="secondary" onclick={stay}>Cancel</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus disabled={saving} onclick={() => { closing = true; void save(); }}>Save</button>
    </div>
  </Modal>
{:else if dialog === "changed"}
  <Modal width={440} label="The file has changed" onclose={stay}>
    <h2>Overwrite "{name}"?</h2>
    <p>Since you opened it, {changed}. If you overwrite it, the version on the server is replaced by yours.</p>
    <div class="acts">
      <button class="secondary danger" onclick={() => save(true)}>Overwrite</button>
      <!-- svelte-ignore a11y_autofocus -->
      <button class="primary" autofocus onclick={stay}>Cancel</button>
    </div>
  </Modal>
{/if}

<style>
  .window { height: 100%; display: flex; flex-direction: column; }
  .text { flex: 1; min-height: 0; -webkit-user-select: text; user-select: text; }
  section { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 16px; padding: 24px; text-align: center; }
  section p { margin: 0; max-width: 440px; font-size: 14px; color: var(--text); overflow-wrap: anywhere; -webkit-user-select: text; user-select: text; }
  /* The text appears with a delay so that it does not flash for small files. */
  .opening { opacity: 0; animation: appear 0.1s 0.3s forwards; }
  @keyframes appear { to { opacity: 1; } }
  .image { flex: 1; min-height: 0; display: grid; overflow: auto; }
  .image img { margin: auto; }
  .image:not(.actual) { grid-template: minmax(0, 1fr) / minmax(0, 1fr); padding: 12px; }
  .image:not(.actual) img { max-width: 100%; max-height: 100%; }
  video { flex: 1; min-height: 0; width: 100%; background: #000; }
  .note { flex: none; display: flex; align-items: center; gap: 12px; padding: 8px 14px; background: var(--warn-bg); }
  .note span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .bad { background: var(--bad-bg); }
  .bad button { height: 30px; }
  footer { flex: none; display: flex; align-items: center; gap: 14px; height: 28px; padding: 0 14px; border-top: 1px solid var(--line); font-size: 12px; color: var(--soft); }
  footer span { white-space: nowrap; }
  footer .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  footer button { height: 22px; padding: 0 10px; border-radius: 4px; background: var(--button); color: var(--ink); }
  h2 { margin: 0 0 8px; font-size: 20px; line-height: 1.25; font-weight: 600; overflow-wrap: anywhere; }
  p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--text); }
  .danger { color: var(--danger); }
  .acts { display: flex; justify-content: flex-end; gap: 8px; margin-top: 20px; }
</style>
