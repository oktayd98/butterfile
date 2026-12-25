<script lang="ts">
  import { onMount } from 'svelte';
  import { DemoApp } from '../demo/app.svelte';
  import AppWindow from '../demo/AppWindow.svelte';

  let app = $state(new DemoApp());
  let typed = $state('');
  let element = $state<HTMLDivElement>();
  let view = $state<AppWindow>();

  // The app opens with something to look at, also before the scripts have loaded.
  app.computerShown = true;
  app.type(app.servers[0], 'tail -n 3 logs/access.log');

  // --- The tour: a pointer that uses the app by itself until the visitor does ---
  let cursor = $state<{ x: number; y: number; time: number; pressed: boolean } | null>(null);
  /** Changes when a tour starts or ends, so that the steps of an older one stop. */
  let turn = 0;
  let touring = $state(false);
  let started = $state(false);

  class Stopped extends Error {}

  const wait = (ms: number, mine: number) =>
    new Promise<void>((resolve, reject) =>
      setTimeout(() => (mine === turn ? resolve() : reject(new Stopped())), ms),
    );

  /** The middle of a part of the window, in pixels from the window's corner. */
  function place(name: string) {
    const target = element?.querySelector(`[data-tour="${CSS.escape(name)}"]`);
    if (!target) throw new Stopped();
    const box = target.getBoundingClientRect();
    const frame = element!.getBoundingClientRect();
    return {
      x: box.left - frame.left + Math.min(box.width / 2, 90),
      y: box.top - frame.top + box.height / 2,
    };
  }

  async function point(name: string, mine: number) {
    const to = place(name);
    const time = 350 + Math.hypot(to.x - cursor!.x, to.y - cursor!.y) * 0.9;
    cursor = { ...to, time, pressed: false };
    await wait(time + 120, mine);
  }

  async function press(name: string, mine: number, action: () => void) {
    await point(name, mine);
    cursor!.pressed = true;
    await wait(130, mine);
    cursor!.pressed = false;
    action();
  }

  async function dragAcross(file: string, to: string, mine: number) {
    await point(`computer-${file}`, mine);
    const from = { ...cursor! };
    const end = place(to);
    app.selected = { side: 'computer', name: file };
    cursor!.pressed = true;
    await wait(200, mine);
    const steps = 45;
    for (let i = 1; i <= steps; i++) {
      const t = i / steps;
      const eased = t * t * (3 - 2 * t);
      const frame = element!.getBoundingClientRect();
      cursor = {
        x: from.x + (end.x + 60 - from.x) * eased,
        y: from.y + (end.y - from.y) * eased,
        time: 0,
        pressed: true,
      };
      view!.dragTo(file, 'computer', frame.left + cursor.x, frame.top + cursor.y);
      await wait(18, mine);
    }
    const item = app.computerFolder.items.find(({ name }) => name === file);
    if (item) view!.drop(item, 'computer');
    app.selected = null;
    cursor!.pressed = false;
  }

  async function type(text: string, mine: number) {
    for (const letter of text) {
      typed += letter;
      await wait(55, mine);
    }
    await wait(250, mine);
    app.type(app.tab.server, typed);
    typed = '';
  }

  async function tour() {
    const mine = ++turn;
    app = new DemoApp();
    app.computerShown = true;
    app.type(app.servers[0], 'tail -n 3 logs/access.log');
    typed = '';
    touring = true;
    cursor = {
      x: element!.clientWidth * 0.62,
      y: element!.clientHeight * 0.55,
      time: 0,
      pressed: false,
    };
    try {
      await wait(900, mine);
      await dragAcross('catalog-2027.pdf', 'server-package.json', mine);
      await wait(2300, mine);
      await press('server-nginx.conf', mine, () =>
        app.enter(
          'server',
          app.folder.items.find(({ name }) => name === 'nginx.conf')!,
        ),
      );
      await wait(2200, mine);
      app.opened = null;
      await press('server-shop-media', mine, () => app.open(app.servers[3]));
      await wait(1700, mine);
      await press('server-staging-01', mine, () => app.open(app.servers[2]));
      app.panel = 'terminal';
      await wait(700, mine);
      await type('ls -l', mine);
      await wait(1500, mine);
      await press('tab-web-01', mine, () => (app.current = 0));
      await wait(600, mine);
    } catch (error) {
      if (!(error instanceof Stopped)) throw error;
    }
    if (mine === turn) stop();
  }

  function stop() {
    turn++;
    touring = false;
    cursor = null;
  }

  /** The visitor takes over. */
  function takeOver() {
    if (!touring) return;
    typed = '';
    stop();
  }

  onMount(() => {
    // Two lists don't fit side by side on a phone.
    if (element!.clientWidth < 700) app.computerShown = false;
    started = true;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (still || element!.clientWidth < 860) return stop;
    const seen = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        seen.disconnect();
        void tour();
      },
      { threshold: 0.45 },
    );
    seen.observe(element!);
    return () => {
      seen.disconnect();
      stop();
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={['stage', { started }]} onpointerdowncapture={takeOver} onkeydowncapture={takeOver}>
  <AppWindow {app} bind:typed bind:element bind:this={view} />
  {#if cursor}
    <svg
      class={['cursor', { pressed: cursor.pressed }]}
      style:transform="translate({cursor.x}px, {cursor.y}px)"
      style:transition-duration="{cursor.time}ms"
      width="22"
      height="26"
      viewBox="0 0 22 26"
      aria-hidden="true"
    >
      <path
        d="M2 2v19l5-4.5 3.3 7.3 3.6-1.6L10.7 15H18z"
        fill="#fff"
        stroke="#111"
        stroke-width="1.6"
      />
    </svg>
  {/if}
</div>
<p>
  This window works. The servers in it are made up, so you can
  <span class="wide">drag files, open them,</span><span class="narrow">open files</span>
  and type in the terminal.
  <button type="button" onclick={() => (touring ? stop() : void tour())}>
    {touring ? 'Stop the tour' : 'Play the tour'}
  </button>
</p>

<style>
  .stage {
    position: relative;
    height: 620px;
    overflow: hidden;
    border-radius: 10px;
    box-shadow: 0 0 0 1px var(--rule);
  }
  .cursor {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 8;
    pointer-events: none;
    transition-property: transform;
    transition-timing-function: cubic-bezier(0.45, 0.05, 0.25, 1);
    filter: drop-shadow(0 2px 4px rgb(0 0 0 / 0.4));
  }
  .cursor.pressed path {
    fill: #ffd668;
  }
  p {
    margin-top: 20px;
    color: var(--mute);
    font-size: 15px;
  }
  button {
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--link);
    font: inherit;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .narrow {
    display: none;
  }
  @media (max-width: 720px) {
    .stage {
      height: 540px;
    }
    .stage:not(.started) :global([data-side='computer']) {
      display: none;
    }
    .narrow {
      display: inline;
    }
    .wide,
    button {
      display: none;
    }
  }
</style>
