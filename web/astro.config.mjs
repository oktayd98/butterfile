import svelte from '@astrojs/svelte';
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://oktayd98.github.io',
  base: '/butterfile',
  integrations: [svelte()],
});
