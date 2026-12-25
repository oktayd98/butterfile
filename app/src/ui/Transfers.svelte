<script lang="ts">
  import { api, type Transfer } from "../lib/api";
  import { COMPUTER, items, last, size } from "../lib/format";
  import { store, type DragOut } from "../lib/state.svelte";

  // Speed is computed from the difference between updates and smoothed.
  const speeds = new Map<string, { at: number; done: number; rate: number }>();
  function speed(key: string, done: number): number {
    const now = performance.now();
    const before = speeds.get(key);
    if (!before || done < before.done) {
      speeds.set(key, { at: now, done, rate: 0 });
      return 0;
    }
    const seconds = (now - before.at) / 1000;
    if (seconds < 0.25) return before.rate;
    const current = (done - before.done) / seconds;
    const rate = before.rate ? before.rate * 0.7 + current * 0.3 : current;
    speeds.set(key, { at: now, done, rate });
    return rate;
  }

  function running(key: string, done: number, total: number): string {
    const rate = speed(key, done);
    if (!rate) return "Running";
    const left = Math.ceil((total - done) / rate);
    return `${size(rate)}/s, ${left < 90 ? `${left} s` : `${Math.ceil(left / 60)} min`} left`;
  }

  function note(t: Transfer): string {
    switch (t.state) {
      case "waiting": return "Waiting";
      case "running": return running(`y${t.id}`, t.done, t.total);
      case "paused": return "Paused";
      case "cancelled": return "Cancelled";
      case "done": {
        const down = t.direction === "download";
        const skipped = t.skipped ? `${items(t.skipped, "file")} skipped` : "";
        if (skipped) return t.filesTotal ? `${items(t.filesTotal, "file")} ${down ? "downloaded" : "uploaded"}, ${skipped}` : skipped;
        if (t.filesTotal > 1) return `${items(t.filesTotal, "file")} ${down ? "downloaded" : "uploaded"}`;
        return down ? "Downloaded" : "Uploaded";
      }
      default: return t.message ?? "Failed";
    }
  }
  const way = (t: Transfer) =>
    t.direction === "download" ? `${store.name(t.server)} → ${store.computer.title(t.to)}` : `${COMPUTER} → ${store.name(t.server)}, ${last(t.to)}`;
  const dragNote = (d: DragOut) =>
    d.state === "running" ? running(`s${d.id}`, d.done, d.total)
    : d.state === "failed" ? (d.message ?? "Failed")
    : d.state === "done" ? "Copied" : "Cancelled";
  const percent = (done: number, total: number, finished: boolean) =>
    finished ? 100 : total ? Math.min(100, Math.floor((done / total) * 100)) : 0;
</script>

{#snippet row(name: string, way: string, pct: number, state: string, text: string)}
  <span class="cut" title={name}>{name}</span>
  <span class="cut dim" title={way}>{way}</span>
  <span class="track"><span class={state} style:width="{pct}%"></span></span>
  <span class="pct">{pct}%</span>
  <span class="cut dim" title={text}>{text}</span>
{/snippet}

<div class="all">
  {#each store.dragOuts as d (d.id)}
    <div class="row">
      {@render row(d.name, `${store.name(d.server)} → ${COMPUTER}`, percent(d.done, d.total, d.state === "done"), d.state, dragNote(d))}
      <span class="acts">{#if d.state !== "running"}<button class="h" onclick={() => store.forgetDrag(d.id)}>Remove</button>{/if}</span>
    </div>
  {/each}
  {#each store.transfers as t (t.id)}
    <div class="row">
      {@render row(t.name, way(t), percent(t.done, t.total, t.state === "done"), t.state, note(t))}
      <span class="acts">
        {#if t.state === "running"}<button class="h" onclick={() => api.steer(t.id, "pause")}>Pause</button>
        {:else if t.state === "paused"}<button class="h" onclick={() => api.steer(t.id, "resume")}>Resume</button>
        {:else if t.state === "conflict"}<button class="h" onclick={() => (store.deciding = t.id)}>Choose…</button>
        {:else if t.state === "failed" || t.state === "cancelled"}<button class="h" onclick={() => store.retry(t)}>Try again</button>{/if}
        {#if t.state === "running" || t.state === "paused" || t.state === "waiting"}<button class="h" onclick={() => api.steer(t.id, "cancel")}>Cancel</button>
        {:else}<button class="h" onclick={() => store.forget(t.id)}>Remove</button>{/if}
      </span>
    </div>
  {/each}
  {#if !store.transfers.length && !store.dragOuts.length}<p>No transfers. To upload, drag files from your computer into the list. To download, right-click in the list.</p>{/if}
</div>

<style>
  .all { height: 100%; overflow: auto; padding: 4px 18px; }
  .row { display: grid; grid-template-columns: minmax(0, 1.3fr) minmax(0, 1.3fr) minmax(0, 1.2fr) 44px minmax(0, 1.5fr) 184px; gap: 14px; align-items: center; height: 40px; border-bottom: 1px solid var(--line); }
  .cut { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dim { color: var(--mute); }
  .track { height: 5px; border-radius: 3px; background: var(--field); overflow: hidden; }
  .track > span { display: block; height: 100%; background: var(--text); }
  .track > .failed, .track > .conflict { background: var(--warn); }
  .track > .done { background: var(--good); }
  .track > .cancelled { background: var(--dim); }
  .pct { text-align: right; }
  .acts { display: flex; justify-content: flex-end; gap: 6px; }
  .acts button { height: 28px; padding: 0 10px; border-radius: 5px; background: var(--bar); white-space: nowrap; }
  p { margin: 18px 0; color: var(--mute); }
</style>
