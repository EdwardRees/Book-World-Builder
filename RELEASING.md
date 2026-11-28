# Releasing WorldForge

## Before you tag

1. Bump the version in **three** places (a test, `src/lib/release.test.ts`, fails if they differ):
   `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`. Then run `cargo check --manifest-path src-tauri/Cargo.toml` once so `Cargo.lock` follows.
2. `pnpm check && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml` all pass.
3. Add the release to `CHANGELOG.md`.
4. If you added a migration, check it against a **copy** of your real database (never the live one):
   copy the whole data folder including `-wal` and `-shm`, then
   `WF_SANITY_DB=<copy> cargo test --manifest-path src-tauri/Cargo.toml real_database -- --ignored`.
5. Smoke test a release build by hand (below).

## Build locally

```
pnpm install
pnpm tauri build
```

Output is in `src-tauri/target/release/bundle/` (`macos/WorldForge.app`, `dmg/`). On Linux you need the
WebKitGTK packages listed in `.github/workflows/release.yml`. Each OS builds its own installers.

Smoke test checklist: it opens, create a world and a book, write a chapter, add an entry and see it
highlighted, close and reopen (data persists), export DOCX and EPUB, open Print / PDF, switch themes.

## Publish via GitHub

```
git tag v2.0.0
git push origin v2.0.0
```

The `Release` workflow builds macOS (Apple Silicon and Intel), Windows and Linux and attaches the
installers to a **draft** release. Try the downloads, then press Publish on GitHub.

## Signing (optional, recommended before sharing widely)

Unsigned apps work, but the OS warns:

- **macOS**: Gatekeeper says the app "cannot be opened". Users can right-click the app and choose Open, or run
  `xattr -dr com.apple.quarantine /Applications/WorldForge.app`. To sign and notarise you need an Apple
  Developer account (paid). Add these repository secrets and the workflow picks them up:
  `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`,
  `APPLE_PASSWORD` (an app-specific password), `APPLE_TEAM_ID`.
- **Windows**: SmartScreen warns on unsigned installers ("More info", then "Run anyway"). Signing needs a
  code-signing certificate; see https://v2.tauri.app/distribute/sign/windows/.

## Where user data lives

The database and assets are in the app data folder for the identifier `com.worldforge.app`
(macOS: `~/Library/Application Support/com.worldforge.app`). Uninstalling the app does not remove it, and
a new version opens and migrates the same data. Back up that folder before a major upgrade.

## Not set up yet

- Auto-update (needs the Tauri updater plugin and a signing key pair you generate and keep safe).
- Signed and notarised builds (above).
