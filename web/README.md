# Butterfile website

The website at <https://oktayd98.github.io/butterfile/>. It is a static page built with
[Astro](https://astro.build), with [Svelte](https://svelte.dev) for the interactive demos.

## Development

Needs Node.js 22.12 or newer. Run these in this folder.

```sh
npm install
npm run dev      # local server with live reload
npm run check    # type check
npm run format   # format the code
npm run build    # write the site to dist/
npm run preview  # serve dist/ locally
```

## Where things are

- `src/config.ts`: installer addresses and the notes under the download buttons. A system without an
  address isn't offered.
- `src/components/`: one component for each section of the page. The parts that react to the visitor
  are Svelte components.
- `src/data/`: the sample files, servers and terminal session shown in the demos.
- `src/lib/papers/`: the paper sheets drawn on canvas. `sheet.ts` draws one sheet, `canvas.ts` adds
  blur and shadows, `scenes.ts` decides how the sheets move.
- `src/lib/motion.ts`: starts and stops animations with visibility and with the visitor's reduced
  motion setting.

## Deployment

When something in this folder changes on `master`, `.github/workflows/website.yml` publishes the site
to GitHub Pages, at <https://oktayd98.github.io/butterfile/>.
