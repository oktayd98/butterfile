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
- `src/pages/index.astro`: the order of the sections.
- `src/components/`: one component for each section of the page. The parts that react to the visitor
  are Svelte components.
- `src/demo/`: a small imitation of the app, with made-up servers and files. `app.svelte.ts` holds
  its state, `files.ts` the sample files and `shell.ts` the commands of the terminal. The colors in
  `demo.css` come from `app/src/app.css`, so update them when the app's colors change.
- `src/styles/global.css`: the colors of the page in both themes, buttons and text styles.

## Deployment

When something in this folder changes on `master`, `.github/workflows/website.yml` publishes the site
to GitHub Pages, at <https://oktayd98.github.io/butterfile/>.
