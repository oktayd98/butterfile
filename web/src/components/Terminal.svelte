<script lang="ts">
  import { onMount } from 'svelte';
  import { siteFiles } from '../data/server';
  import { prompt, session } from '../data/terminal';
  import { playInView, Timeline } from '../lib/motion';
  import FileColumns from './FileColumns.svelte';

  const lastLine = session.length - 1;
  const finished = { line: lastLine, characters: session[lastLine].text.length };

  let open = $state(true);
  /** The line being written, and how much of it is visible. */
  let progress = $state(finished);
  let tookOver = false;

  let section: HTMLElement;
  const timeline = new Timeline();

  const visibleLines = $derived(
    session.slice(0, progress.line + 1).map((line, i) => ({
      ...line,
      text: i === progress.line && line.typed ? line.text.slice(0, progress.characters) : line.text,
    })),
  );

  function toggle() {
    tookOver = true;
    timeline.clear();
    progress = finished;
    open = !open;
  }

  onMount(() => {
    function play() {
      timeline.clear();
      if (tookOver) return;
      open = false;
      progress = { line: 0, characters: 0 };
      timeline.after(500, () => (open = true));

      let time = 900;
      session.forEach(({ text, typed }, line) => {
        timeline.after(time, () => (progress = { line, characters: 0 }));
        if (typed && text) {
          time += 500;
          for (let characters = 1; characters <= text.length; characters++) {
            time += 48;
            timeline.after(time, () => (progress = { line, characters }));
          }
          time += 260;
        } else {
          time += 90;
        }
      });
      timeline.after(time + 5000, play);
    }

    return playInView(section, play, () => {
      timeline.clear();
      if (tookOver) return;
      open = true;
      progress = finished;
    });
  });
</script>

<section id="terminal" bind:this={section}>
  <div class="wrap intro">
    <h2>The terminal opens under your files</h2>
    <div class="side">
      <p>
        Each tab has its own, already connected to that server. Close it when you don’t need it.
      </p>
      <button onclick={toggle} aria-expanded={open} aria-controls="terminal-panel">
        <svg
          width="20"
          height="20"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.3"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <rect x="1.5" y="2.5" width="13" height="11" rx="1.5" />
          <path d="M4.5 6l2 2-2 2M8.5 10h3" />
        </svg>
        {open ? 'Close terminal' : 'Open terminal'}
      </button>
    </div>
  </div>

  <div class="perspective">
    <div class="window" data-tilt>
      <div class="wrap files">
        {#each siteFiles as file (file.name)}
          <div class="row"><FileColumns {file} gap={12} /></div>
        {/each}
      </div>
      <div class="panel" class:closed={!open} id="terminal-panel">
        <div class="wrap output">
          {#each visibleLines as { text, typed }, i (i)}
            <div class:typed>
              {#if typed}<span class="prompt">
                  {prompt}
                </span>{/if}{text}{#if typed && i === visibleLines.length - 1}<span
                  class="caret"
                  aria-hidden="true"
                ></span>{/if}
            </div>
          {/each}
        </div>
      </div>
    </div>
  </div>
</section>

<style>
  section {
    padding-top: 140px;
  }

  .intro {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 28px 60px;
    padding-bottom: 56px;
  }

  h2 {
    max-width: 820px;
  }

  .side {
    max-width: 420px;
  }

  p {
    margin-bottom: 18px;
    color: var(--text);
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 46px;
    padding: 0 18px 0 14px;
    border-radius: 8px;
    background: var(--panel-raised);
    font-size: 16px;
    font-weight: 600;
  }

  .perspective {
    perspective: 1500px;
    overflow: hidden;
  }

  .window {
    position: relative;
    height: 540px;
    background: var(--panel);
    transform: rotateX(calc(var(--tilt, 0) * -34deg)) scale(calc(1 - var(--tilt, 0) * 0.12));
    transform-origin: 50% 100%;
    overflow: hidden;
  }

  .files {
    padding-top: 14px;
    font-size: 16px;
  }

  .row {
    height: 46px;
  }

  .panel {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 380px;
    border-top: 3px solid var(--production-line);
    background: #0c0d0f;
    transition:
      transform 0.7s cubic-bezier(0.2, 0.85, 0.2, 1),
      visibility 0s;
  }

  .panel.closed {
    transform: translateY(101%);
    visibility: hidden;
    transition-delay: 0s, 0.7s;
  }

  .output {
    padding-top: 30px;
    color: #c3c5cc;
    font: 22px/1.65 var(--mono);
    overflow-wrap: anywhere;
  }

  .typed {
    color: #fff;
  }

  .prompt {
    color: var(--production-line);
    white-space: pre-wrap;
  }

  .caret {
    display: inline-block;
    width: 0.6em;
    height: 1.15em;
    margin-left: 2px;
    background: var(--white);
    vertical-align: -0.2em;
    animation: blink 1.1s steps(1) infinite;
  }

  @keyframes blink {
    50% {
      opacity: 0;
    }
  }

  @media (max-width: 900px) {
    .window {
      transform: none;
    }

    .output {
      font-size: 14px;
    }
  }
</style>
