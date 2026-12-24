<script lang="ts">
  import { onMount } from 'svelte';
  import { groups } from '../data/server';
  import { playInView, Timeline } from '../lib/motion';
  import FileColumns from './FileColumns.svelte';

  let selected = $state(0);
  let previous = $state(0);
  /** Counts the color changes. Every change plays the wipe again. */
  let changes = $state(0);
  let origin = $state({ x: '0%', y: '0%' });
  let choseOne = false;

  let section: HTMLElement;
  const buttons: HTMLElement[] = [];
  const timeline = new Timeline();

  const group = $derived(groups[selected]);

  function show(index: number) {
    if (index === selected) return;
    const button = buttons[index].getBoundingClientRect();
    const area = section.getBoundingClientRect();
    origin = {
      x: `${((button.left + button.width / 2 - area.left) / area.width) * 100}%`,
      y: `${((button.top + button.height / 2 - area.top) / area.height) * 100}%`,
    };
    previous = selected;
    selected = index;
    changes++;
  }

  function choose(index: number) {
    choseOne = true;
    timeline.clear();
    show(index);
  }

  onMount(() => {
    function play() {
      timeline.clear();
      if (choseOne) return;
      timeline.after(2800, () => {
        show((selected + 1) % groups.length);
        play();
      });
    }
    return playInView(section, play, () => timeline.clear());
  });
</script>

<section
  id="colors"
  bind:this={section}
  style:background={groups[previous].fill}
  style:--fill={group.fill}
  style:--group-line={group.line}
  style:--tint={group.tint}
>
  {#key changes}
    <div
      class="wipe"
      class:moving={changes > 0}
      style:--x={origin.x}
      style:--y={origin.y}
      aria-hidden="true"
    ></div>
  {/key}

  <div class="wrap">
    <div class="intro">
      <h2>Pick a color for each group of servers</h2>
      <p>
        The tab, the address bar and the terminal prompt all use it. It’s an easy way to tell
        production from test when you have both open.
      </p>
    </div>

    <div class="choices">
      {#each groups as { name, fill, line }, i (name)}
        <button
          class="choice"
          aria-pressed={i === selected}
          bind:this={buttons[i]}
          onclick={() => choose(i)}
        >
          <i style:background={i === selected ? fill : line}></i>{name}
        </button>
      {/each}
    </div>

    <div class="perspective">
      <div class="window" data-tilt>
        <div class="tabs">
          {#each groups as { server, line }, i (server)}
            <button class="tab" class:active={i === selected} onclick={() => choose(i)}>
              <i class="wide-only" style:background={i === selected ? '#fff' : line}></i>{server}
            </button>
          {/each}
        </div>
        <div class="toolbar">
          <div class="address">
            <span class="badge">{group.name}</span>
            <span class="wide-only">{group.server}</span>
            <span class="wide-only separator">›</span>
            <span>{group.path[0]}</span>
            <span class="separator">›</span>
            <b>{group.path[1]}</b>
          </div>
        </div>
        <div class="files">
          {#each group.folders as file (file.name)}
            <div class="row"><FileColumns {file} gap={12} /></div>
          {/each}
        </div>
        <div class="prompt">{group.prompt} <span class="caret"></span></div>
      </div>
    </div>
  </div>
</section>

<style>
  section {
    padding-top: 130px;
    overflow: hidden;
  }

  .wipe {
    position: absolute;
    inset: 0;
    background: var(--fill);
  }

  .wipe.moving {
    animation: wipe 0.9s cubic-bezier(0.5, 0, 0.2, 1);
  }

  @keyframes wipe {
    from {
      clip-path: circle(0% at var(--x) var(--y));
    }

    to {
      clip-path: circle(150% at var(--x) var(--y));
    }
  }

  .wrap {
    position: relative;
  }

  .intro {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 28px 60px;
    margin-bottom: 40px;
  }

  h2 {
    max-width: 1160px;
    font-size: clamp(44px, 7.4vw, 106px);
  }

  p {
    max-width: 400px;
  }

  i {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 2px;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 36px;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 56px;
    padding: 0 24px 0 20px;
    border-radius: 8px;
    background: rgb(0 0 0 / 0.32);
    color: #fff;
    font-weight: 600;
    transition: background 0.4s;
  }

  .choice i {
    width: 12px;
    height: 12px;
    border-radius: 3px;
  }

  .choice[aria-pressed='true'] {
    background: #fff;
    color: var(--ink);
  }

  .choice:focus-visible {
    outline-color: #fff;
  }

  .perspective {
    perspective: 1700px;
  }

  .window {
    border-radius: 14px 14px 0 0;
    background: var(--panel);
    box-shadow: 0 0 70px rgb(0 0 0 / 0.4);
    font-size: 16px;
    transform: rotateX(calc(var(--tilt, 0) * -26deg)) translateY(calc(var(--tilt, 0) * 60px));
    transform-origin: 50% 100%;
    overflow: hidden;
  }

  .tabs {
    display: flex;
    align-items: flex-end;
    gap: 4px;
    height: 54px;
    padding: 0 14px;
    border-bottom: 3px solid var(--fill);
    background: var(--panel-deep);
    transition: border-color 0.6s;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
    height: 44px;
    padding: 0 22px 0 16px;
    border-radius: 9px 9px 0 0;
    color: #c3c5cc;
    font-weight: 600;
    white-space: nowrap;
    transition: background 0.5s;
    overflow: hidden;
  }

  .tab.active {
    background: var(--fill);
    color: #fff;
  }

  .toolbar {
    padding: 12px 14px;
    background: var(--panel-raised);
  }

  .address {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 44px;
    padding: 0 8px;
    border-radius: 7px;
    background: var(--tint);
    white-space: nowrap;
    transition: background 0.6s;
    overflow: hidden;
  }

  .badge {
    padding: 3px 12px;
    border-radius: 5px;
    background: var(--fill);
    transition: background 0.6s;
  }

  .separator {
    color: #c3c5cc;
  }

  .files {
    padding: 8px 14px 14px;
  }

  .row {
    height: 40px;
    padding: 0 12px;
  }

  .prompt {
    padding: 22px 26px 44px;
    background: var(--panel-deep);
    color: var(--group-line);
    font: 17px/1.6 var(--mono);
    transition: color 0.6s;
    overflow-wrap: anywhere;
  }

  .caret {
    display: inline-block;
    width: 10px;
    height: 20px;
    background: currentColor;
    vertical-align: -4px;
  }

  @media (max-width: 900px) {
    .window {
      transform: none;
    }

    .prompt {
      font-size: 14px;
    }
  }
</style>
