# WorldForge landing page

A static, single-page site: plain HTML and CSS, no JavaScript, no build step, no external fonts, scripts or trackers (it works offline). Colours and fonts come from the app's own Light and Dark themes, and the page follows the visitor's light or dark preference.

```
site/
  index.html          the page
  style.css           all styles (theme variables copied from src/lib/themes/light.json and dark.json)
  img/                screenshots (PNG) and the icon (copied from branding/icon.svg)
  tools/              how the screenshots are made (see below)
```

## Preview locally

Any static file server works. From the repository root:

```sh
python3 -m http.server 8080 --directory site     # then open http://localhost:8080
# or
npx serve site
```

Opening `site/index.html` directly from disk also works.

## Deploy to Vercel

The site is deployed by Vercel's Git integration, so there is no deploy workflow in this repository. In the Vercel project:

- **Root Directory**: `site`
- **Framework Preset**: Other. Build Command and Install Command: leave empty (`site/vercel.json` already sets them to none). Output Directory: `.`

Every push to the production branch deploys, and other branches and pull requests get preview URLs. To limit builds to site changes, set **Settings, Git, Ignored Build Step** to `git diff --quiet HEAD^ HEAD -- site/`.

`site/vercel.json` adds clean URLs, security headers (a strict Content Security Policy that allows only same-origin images and CSS, so **no inline styles or scripts: put new styles in `style.css`**) and long-lived caching for `img/`. `site/.vercelignore` keeps `tools/` and this README out of the deployment. Links are relative, so a custom domain needs no changes. Deploy by hand with `npx vercel --prod` from `site/` if you ever need to.

## Editing the page

- The "Open WorldForge in your browser" link in the Download section points at the placeholder `https://app.worldforge.example/`. **Replace it with the real address of the web app** (see WEB.md, Phase 6, for how it is hosted) before launching.
- Download links all point at `https://github.com/EdwardRees/Book-World-Builder/releases/latest`. Asset file names are deliberately not hard-coded.
- Keep the claims in sync with the root `README.md` (Features, Platforms and installing, Known gaps) and `RELEASING.md` (the unsigned-build first-run steps).
- Screenshots need `width` and `height` attributes in `index.html` that match the PNGs (the page uses them to avoid layout jumps).

## Regenerating the screenshots

The screenshots are of the real app, not mock-ups. The Tauri backend does not exist in a browser, so the app is run with `pnpm dev` and a stand-in for `window.__TAURI_INTERNALS__.invoke` is injected before it starts:

- `tools/tauri-stub.js` holds the invented sample world ("Veyra": a book, ten chapters, entries with aliases, relationships, a family, a calendar and timeline events, a board, story-lens facts) and answers every command the captured screens send. It also returns generated SVG portraits (not photographs) for entry images. Commands it does not know return an empty value and are listed in `window.__wfMissing`, which the capture script prints.
- `tools/capture.mjs` opens each screen, performs the few clicks needed (choose the Irony gaps tab, zoom the timeline, open the EPUB preview and so on) and saves a 1600 pixel wide PNG per screen: `hero-light` and `hero-dark` (the reading view under the Light and Dark themes), `entry`, `graph`, `timeline`, `board`, `lens`, `export` and `themes`.
- `tools/optimise.mjs` recompresses the PNGs losslessly with `zopflipng` if it is installed (each file should stay under about 300 KB).

Playwright is not a dependency of the repository, so install it in a throwaway folder and run the script from there (it resolves `playwright` from the current directory):

```sh
pnpm install && pnpm dev                       # terminal 1, in the repo root: serves http://127.0.0.1:1420

mkdir /tmp/wf-capture && cd /tmp/wf-capture    # terminal 2
npm init -y && npm i playwright && npx playwright install chromium
node "<repo>/site/tools/capture.mjs"           # all screens; or name some: ... capture.mjs graph lens
node "<repo>/site/tools/optimise.mjs"
```

If Playwright's browser cannot be downloaded, set `CHROME` to the path of any Chromium or Chrome binary. Stop the dev server afterwards. The stub never touches the real database or the installed app.

Two things in the screenshots are not produced by the app's own backend: the sample data itself, and the EPUB preview pages. The Rust exporter cannot run in a browser, so `epub_preview_cmd` in the stub is hand-written to follow `src-tauri/src/export/epub.rs` (same element and class names, the stylesheet rules those pages use with their values worked out for the default book style). Everything drawn on screen is the app's own components.
