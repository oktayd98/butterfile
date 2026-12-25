<script lang="ts">
  import { nginxConf, today, type File } from '../demo/files';
  import FileWindow from '../demo/FileWindow.svelte';

  const text = nginxConf.trimEnd();
  // The change in the editor is waiting to be saved.
  const config = $state<File>({
    kind: 'file',
    name: 'nginx.conf',
    modified: '2026-12-02 13:48',
    mode: 'rw-r--r--',
    size: text.length,
    text: text.replace('30d', '7d'),
  });
  const picture: File = {
    kind: 'file',
    name: 'harbor.jpg',
    modified: '2026-11-28 14:35',
    mode: 'rw-r--r--',
    size: 187_392,
    picture: true,
  };
  let front = $state<'text' | 'picture'>('picture');

  function save(text: string) {
    Object.assign(config, { text, size: text.length, modified: today });
  }
</script>

<div class="windows">
  <div
    class={['text', { front: front === 'text' }]}
    onpointerdowncapture={() => (front = 'text')}
    onfocusin={() => (front = 'text')}
  >
    <FileWindow file={config} path="web-01: /var/www/shop/nginx.conf" draft={text} onsave={save} />
  </div>
  <div
    class={['picture', { front: front === 'picture' }]}
    onpointerdowncapture={() => (front = 'picture')}
  >
    <FileWindow file={picture} path="shop-media: /harbor.jpg" />
  </div>
</div>

<style>
  .windows {
    position: relative;
    height: 560px;
  }
  .windows > div {
    position: absolute;
  }
  .windows > .front {
    z-index: 1;
  }
  .text {
    top: 0;
    left: 0;
    width: min(740px, 72%);
    height: 440px;
  }
  .picture {
    right: 0;
    bottom: 0;
    width: min(600px, 58%);
    height: 432px;
  }
  @media (max-width: 720px) {
    .windows {
      display: grid;
      grid-template-columns: minmax(0, 1fr);
      gap: 20px;
      height: auto;
    }
    .windows > div {
      position: static;
      width: 100%;
    }
    .windows > .text {
      height: 400px;
    }
    .windows > .picture {
      height: auto;
    }
  }
</style>
