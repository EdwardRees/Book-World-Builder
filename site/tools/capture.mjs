// Regenerates the landing-page screenshots in site/img/ from the real app running in a browser.
//
//   1. In the repo root:   pnpm dev          (serves the app on http://127.0.0.1:1420; stop it afterwards)
//   2. Playwright is not a dependency of this repo. Install it in a throwaway folder and run this script from there,
//      so it is resolved from the current directory (and pnpm's node_modules is left alone):
//        mkdir /tmp/wf-capture && cd /tmp/wf-capture && npm init -y && npm i playwright && npx playwright install chromium
//        node "<repo>/site/tools/capture.mjs" [screen ...]
//      If Playwright's own browser cannot be downloaded, point CHROME at any Chromium/Chrome binary instead.
//   3. node "<repo>/site/tools/optimise.mjs"   (optional: lossless PNG recompression with zopflipng)
//
// The Tauri backend does not exist in a browser, so tauri-stub.js is injected before the app starts. It answers every
// invoke() from an invented sample world. The components on screen are the app's own.
//
// `capture(page, options)` is exported too, so another script can drive it with its own Playwright page.

import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
export const STUB = path.join(here, 'tauri-stub.js');
export const IMG_DIR = path.join(here, '..', 'img');

const VIEW = { width: 1600, height: 1000 };

async function settle(page, ms = 1800) {
  await page.waitForLoadState('networkidle').catch(() => {});
  await page.waitForTimeout(ms);
}

async function open(page, base, url) {
  await page.goto(base + url);
  await settle(page);
}

/** Each screen: file name, route, and what to do once it has loaded. */
const SCREENS = [
  {
    name: 'hero-light', theme: 'light', url: '/read',
    alt: 'Reading view of chapter one with character, place and group names highlighted'
  },
  { name: 'hero-dark', theme: 'dark', url: '/read' },
  { name: 'entry', theme: 'light', url: '/world?entry=e_ysolde' },
  { name: 'graph', theme: 'light', height: 1180, url: '/graph', async run(page) { await page.getByRole('button', { name: 'Fit to view' }).click(); await page.waitForTimeout(500); } },
  {
    name: 'timeline', theme: 'light', height: 830, url: '/timeline',
    async run(page) {
      // Zoom in on the years the book covers, jump to the last event with the keyboard (End), step back to the
      // chapter-one event and open it (Enter), so its details show under the axis.
      for (let i = 0; i < 4; i++) await page.getByRole('button', { name: 'Zoom in' }).click();
      await page.locator('[data-ev]').first().focus();
      await page.keyboard.press('End');
      for (let i = 0; i < 5; i++) await page.keyboard.press('ArrowLeft');
      await page.keyboard.press('Enter');
      await page.waitForTimeout(500);
    }
  },
  {
    name: 'board', theme: 'light', settings: { nav_collapsed: 'true' }, url: '/boards',
    async run(page) {
      await page.getByRole('button', { name: /Who rang the bell/ }).click();
      await page.waitForTimeout(800);
      await page.getByRole('button', { name: 'Fit all' }).click();
      await page.waitForTimeout(500);
    }
  },
  {
    name: 'lens', theme: 'light', url: '/lens',
    async run(page) {
      await page.getByRole('button', { name: 'Irony gaps' }).click();
      await page.waitForTimeout(600);
    }
  },
  {
    name: 'export', theme: 'light', height: 1180, url: '/export',
    async run(page) {
      await page.getByLabel(/EPUB e-book/).check();
      await page.getByRole('button', { name: 'Preview in e-reader' }).click();
      await page.waitForTimeout(800);
      await page.getByRole('button', { name: 'Next' }).click();
      await page.waitForTimeout(600);
      await page.locator('legend', { hasText: 'Chapters' }).evaluate((e) => e.scrollIntoView({ block: 'start' }));
    }
  },
  {
    name: 'themes', theme: 'light', url: '/themes',
    async run(page) {
      await page.getByRole('radio', { name: /^Dark/ }).check({ force: true }); // preview a different theme without applying it
      await page.waitForTimeout(500);
    }
  }
];

/**
 * Takes every screenshot. `page` is a Playwright Page (new context per screen is created from `browser` when given,
 * otherwise the page is reused). Returns a report of commands the stub did not know about.
 */
export async function capture(page, { base = 'http://127.0.0.1:1420', out = IMG_DIR, only = null } = {}) {
  const report = {};
  await page.setViewportSize(VIEW);
  const context = page.context();
  for (const s of SCREENS) {
    if (only && !only.includes(s.name)) continue;
    const p = await context.newPage();
    await p.setViewportSize({ width: VIEW.width, height: s.height ?? VIEW.height });
    await p.addInitScript(`window.__wfSettings = ${JSON.stringify({ theme: s.theme, ...(s.settings ?? {}) })};`); // before the stub reads it
    await p.addInitScript({ path: STUB });
    await open(p, base, s.url);
    if (s.run) await s.run(p);
    report[s.name] = await p.evaluate(() => window.__wfMissing.slice());
    await p.screenshot({ path: path.join(out, s.name + '.png') });
    await p.close();
  }
  return report;
}

// Run directly: node site/tools/capture.mjs [name ...]
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  // Resolve "playwright" from the folder the script is run in, not from the repository.
  const { chromium } = createRequire(path.join(process.cwd(), 'noop.js'))('playwright');
  const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : {});
  const page = await (await browser.newContext({ deviceScaleFactor: 1 })).newPage();
  const only = process.argv.length > 2 ? process.argv.slice(2) : null;
  const report = await capture(page, { only });
  console.log(JSON.stringify(report, null, 2));
  await browser.close();
}
