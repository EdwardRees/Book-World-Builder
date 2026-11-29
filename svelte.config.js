// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";
// @ts-expect-error type error without @types/node package
import process from "node:process";

// `pnpm build:web` (scripts/build.mjs) sets WF_TARGET=web. Every other build is the desktop app's, which has no service
// worker: pointing SvelteKit at a file that does not exist leaves it out. See WEB.md, Phase 6.
const web = process.env.WF_TARGET === "web";

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter({
      fallback: "index.html",
    }),
    // The page registers the worker itself (src/lib/web/update.ts), and only in the browser.
    serviceWorker: { register: false },
    files: web ? {} : { serviceWorker: "src/service-worker.web-only" },
  },
};

export default config;
