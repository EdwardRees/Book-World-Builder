import { defineConfig } from "vite";
import { sveltekit } from "@sveltejs/kit/vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";
// @ts-expect-error type error without @types/node package
import { readFileSync } from "node:fs";
const host = process.env.TAURI_DEV_HOST;

// The web build's wasm files have content-hashed names (src-tauri/web-tests/build.sh web writes static/wasm/manifest.json).
// The worker is given the names at build time. Without a manifest the worker reports that the engine is missing.
let wasmFiles = null;
try {
  wasmFiles = JSON.parse(readFileSync(new URL("./static/wasm/manifest.json", import.meta.url), "utf8"));
} catch {
  /* not built (desktop, or before the first web build) */
}

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [sveltekit()],

  // `__WF_DESKTOP__` is a compile-time constant (scripts/build.mjs sets WF_TARGET), so code behind it is removed from the
  // web build entirely: no chunk, and no entry in the service worker's precache list. Tests and `vite dev` count as desktop.
  define: { __WF_WASM__: JSON.stringify(wasmFiles), __WF_DESKTOP__: JSON.stringify(process.env.WF_TARGET !== "web") },

  // Component tests mount Svelte components in jsdom, which needs the browser build of Svelte.
  resolve: process.env.VITEST ? { conditions: ["browser"] } : undefined,

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
