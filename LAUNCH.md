# WorldForge launch checklist

Everything the code cannot do for you. Nothing here has been run yet: all commits are local and unpushed, and neither the CI `web` job nor the Vercel config has run anywhere. Details live in `WEB.md` (web) and `RELEASING.md` (desktop).

## 1. Push and check CI

- [ ] Review the local commits (`git log --oneline origin/main..main`), then `git push`.
- [ ] Watch the GitHub Actions run. The existing job and the new **`web`** job (first real run) must both be green.
  - If `web` fails, the likely culprits are untested: apt package names, `LLVM_PREFIX=/usr`, and Ubuntu's older binaryen (the wasm may come out slightly larger and trip the 1.8 MB gzip budget).
- [ ] Download the `worldforge-web` artifact (the finished static `build/` folder).

## 2. Deploy the web app (second Vercel project)

The app lives on its own address (for example `app.yourdomain`), separate from the landing page. Vercel cannot build the wasm, so you upload the finished folder; do not use Git-based builds for this project.

- [ ] Create a new, empty Vercel project (framework **Other**, no build command).
- [ ] From the `build/` folder (from the CI artifact, or locally via `src-tauri/web-tests/build.sh web && pnpm build:web`): `npx vercel deploy --prod`.
- [ ] Add your domain, for example `app.yourdomain`.
- [ ] Check the headers on the live URL:
  - [ ] `curl -sI https://<app>/wasm/<file>.wasm` shows `content-type: application/wasm` and `cache-control: ... immutable`
  - [ ] `curl -sI https://<app>/` shows a `Content-Security-Policy` and `max-age=0, must-revalidate`
  - [ ] `curl -sI https://<app>/service-worker.js` is not cached
  - If the wasm headers are wrong, the `"/wasm/(.*)\\.wasm"` pattern in `web/vercel.json` is the first thing to check (never run by Vercel yet).

## 3. Try the live web app

- [ ] In Chrome: create a world, a book and a chapter. Reload and confirm it persisted.
- [ ] Go offline (DevTools, Network, Offline), reload: it still works with your data.
- [ ] Settings, backup: download a backup, delete something, restore, confirm it returns.
- [ ] Export a DOCX and an EPUB. Open Print / PDF and check a real print dialog appears and "Save as PDF" gives a sane file (only tested with a stubbed `print()` so far).
- [ ] Create a custom theme, reload, confirm it persists.
- [ ] Try the "Install app" button.
- [ ] Try Edge, then Safari and Firefox. Untested: OPFS in private windows, print-to-PDF in Safari, install behaviour, two tabs open during an update.
- [ ] Release a trivial update and confirm open tabs show "A new version of WorldForge is ready", and the text survives the reload.

## 4. Landing page

- [ ] In `site/index.html`, replace the placeholder `https://app.worldforge.example/` with the real app address.
- [ ] Vercel landing project: set **Root Directory** to `site`, then redeploy.
- [ ] Confirm the "Open WorldForge in your browser" link works. Keep `site/` free of inline styles and scripts (strict CSP).

## 5. Desktop release

- [ ] Delete `static/wasm/` before any desktop build (the `pnpm build` script also strips it, but be sure), then `pnpm tauri build`.
- [ ] First-run check of the real app: CSP, creating data, close and reopen. Never point tests at `~/Library/Application Support/com.worldforge.app`.
- [ ] Bump the version in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` if releasing something newer than 2.0.0, and add it to `CHANGELOG.md`.
- [ ] `pnpm check && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml`.
- [ ] Smoke test: opens, create world/book/chapter, add an entry, close and reopen, export DOCX and EPUB, Print / PDF, switch themes.
- [ ] `git tag v2.0.0 && git push origin v2.0.0` (builds macOS, Windows and Linux installers into a **draft** release).
- [ ] Download and try the installers (Windows is untested on real hardware), then **Publish** the release. The landing page download links 404 until you do.

## 6. Know before you tell people

- [ ] Web data lives in the browser. Clearing site data deletes books, and there is no sync between devices. Say so plainly and point people at the backup button.
- [ ] Chrome and Edge are recommended. Safari may evict site data after about a week unless the app is installed.
- [ ] Desktop builds are unsigned: macOS Gatekeeper and Windows SmartScreen will warn (see `RELEASING.md` for the workarounds and signing).
- [ ] No auto-update on desktop yet.

## Later releases

- Web: build, then `npx vercel deploy --prod` from `build/`. Open tabs prompt for a reload. If the wasm passes the budget (1,800,000 bytes gzipped, `scripts/web-lib.mjs`), the build fails on purpose.
- Desktop: bump versions, changelog, tag.
