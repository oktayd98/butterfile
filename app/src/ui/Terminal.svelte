<script lang="ts">
  import { FitAddon } from "@xterm/addon-fit";
  import { Terminal } from "@xterm/xterm";
  import "@xterm/xterm/css/xterm.css";
  import { onMount } from "svelte";
  import { api, failure } from "../lib/api";
  import { MAC } from "../lib/keys";
  import { store, type Tab } from "../lib/state.svelte";

  let { tab, visible }: { tab: Tab; visible: boolean } = $props();

  /** Rust is told after this many bytes are drawn, instead of one call per chunk. */
  const ACK = 64 * 1024;

  const light = matchMedia("(prefers-color-scheme: light)");
  /** Most programs choose their colors for a dark terminal; on a light one, xterm darkens what would be hard to read. */
  const look = () => light.matches
    ? {
        minimumContrastRatio: 4.5,
        theme: {
          background: "#fafafb", foreground: "#1c1d21", cursor: "#1c1d21", cursorAccent: "#fafafb", selectionBackground: "#ccd3e0",
          black: "#1c1d21", red: "#b3261e", green: "#1b7a41", yellow: "#8a5c00", blue: "#1f5fae", magenta: "#8a3f9e", cyan: "#0f6f7c", white: "#5c606b",
          brightBlack: "#6a7080", brightRed: "#c93a2e", brightGreen: "#238c4e", brightYellow: "#9c6a00", brightBlue: "#2b72c9", brightMagenta: "#9f4fb5", brightCyan: "#15808f", brightWhite: "#3a3d45",
        },
      }
    : { minimumContrastRatio: 1, theme: { background: "#141518", foreground: "#f1f1f3", cursor: "#f1f1f3", selectionBackground: "#4a4d57" } };

  let box: HTMLDivElement;
  let term: Terminal;
  let fit: FitAddon;
  let id: number | null = null;
  let opening = false;
  let ended = $state(false);
  let destroyed = false;

  const online = $derived(store.links[tab.server]?.state === "on");

  async function open() {
    if (opening || id !== null) return;
    opening = true;
    ended = false;
    let mine: number | null = null;
    let undrawn = 0;
    let early = 0;
    const drawn = (bytes: number) => {
      // Output drawn before the id arrives must be counted too, or the Rust side keeps waiting.
      if (mine === null) return void (early += bytes);
      undrawn += bytes;
      if (undrawn >= ACK) {
        void api.ackTerminal(mine, undrawn);
        undrawn = 0;
      }
    };
    try {
      mine = await api.openTerminal(tab.server, term.cols, term.rows, (bytes) => {
        if (destroyed) return;
        if (bytes.length) return term.write(bytes, () => drawn(bytes.length));
        id = null;
        ended = true;
        term.write("\r\n\x1b[90mThe terminal was closed.\x1b[0m\r\n");
      });
      id = mine;
      if (destroyed) return void api.closeTerminal(mine);
      if (early) drawn(early);
      void api.resizeTerminal(mine, term.cols, term.rows);
    } catch (error) {
      ended = true;
      const failed = failure(error);
      const text = failed.code === "noTerminal" ? "This account only allows file transfers, so a terminal cannot be opened." : `Could not open a terminal: ${failed.message}`;
      if (!destroyed) term.write(`\x1b[33m${text}\x1b[0m\r\n`);
    } finally {
      opening = false;
    }
  }

  onMount(() => {
    const css = getComputedStyle(box);
    term = new Terminal({
      fontFamily: css.getPropertyValue("--mono"),
      fontSize: 13,
      lineHeight: 1.25,
      scrollback: 5000,
      cursorBlink: false,
      ...look(),
    });
    const recolor = () => void (term.options = look());
    light.addEventListener("change", recolor);
    fit = new FitAddon();
    term.loadAddon(fit);
    term.open(box);
    term.onData((data) => id !== null && void api.writeTerminal(id, data).catch(() => {}));
    term.onResize(({ cols, rows }) => id !== null && void api.resizeTerminal(id, cols, rows).catch(() => {}));
    term.attachCustomKeyEventHandler((event) => {
      if (event.type !== "keydown") return true;
      // Command never reaches the shell; copying and pasting are done by the Edit menu.
      if (MAC) return !((event.metaKey && event.key !== "a") || (event.ctrlKey && event.key === "Tab"));
      if (!event.ctrlKey) return true;
      const key = event.key.toLowerCase();
      // Ctrl+C copies when there is a selection, otherwise it sends an interrupt to the shell.
      if (key === "c" && term.hasSelection()) {
        void navigator.clipboard.writeText(term.getSelection());
        term.clearSelection();
        return false;
      }
      // The browser does the pasting; xterm receives it through the `paste` event.
      return !(key === "v" || key === "j" || key === "tab");
    });
    const sizes = new ResizeObserver(() => box.clientHeight && fit.fit());
    sizes.observe(box);
    return () => {
      destroyed = true;
      light.removeEventListener("change", recolor);
      sizes.disconnect();
      if (id !== null) void api.closeTerminal(id);
      term.dispose();
    };
  });

  // The shell opens when it is first shown and whenever the connection is restored.
  let wasOnline = false;
  $effect(() => {
    if (!visible) return;
    if (online && !wasOnline) {
      fit.fit();
      void open();
    }
    wasOnline = online;
  });
</script>

<div class="box" bind:this={box} hidden={!visible}></div>
{#if visible && ended && online}<button class="secondary again" onclick={open}>Open a new terminal</button>{/if}

<style>
  .box { position: absolute; inset: 4px 4px 6px 18px; }
  .box[hidden] { display: none; }
  .again { position: absolute; right: 24px; bottom: 12px; height: 30px; }
</style>
