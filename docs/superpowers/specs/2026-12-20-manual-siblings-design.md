# Manual siblings on the family tree — design

Approach chosen by the user in conversation (2026-12-20): option 3, fully manual siblings plus a suggest-from-shared-parents helper (first picked option 1, then switched to 3).

## Intent
Today siblings are computed from shared parents. To record a character's aunt or uncle (their parent's sibling) the writer must invent a grandparent only to connect them, which is redundant. The writer wants to set siblings directly.

## Goals
- A stored sibling link between two characters, with kind `full`, `half` or `step`. Links are symmetric (one row per pair).
- The app stops inferring full, half and step siblings from parent links.
- Aunts/uncles, cousins, in-laws and the whole-family tree option keep working, now fed by the stored sibling links.
- No existing book loses a sibling: a migration turns every sibling the current code computes into a stored link.
- The family editor can add and remove siblings of a character, choosing the kind.
- A "Suggest from shared parents" button in the Siblings section lists people who share a biological or adoptive parent with the character and are not yet linked, each with the kind (full or half) the old rule would give. The writer ticks the ones to add. Nothing is added without confirmation.
- The tree draws siblings who share no parent on the same row, joined by a sibling connector; siblings who share a parent look as they do now.

## Non-goals
- The helper never adds anything on its own: it only proposes, and the writer confirms.
- No chapter range ("as of chapter") on sibling links: they are always active. Parent-link time ranges still apply to parent links.
- Grandparents, aunts/uncles, cousins and in-laws stay computed, not manual.
- No change to how parents, children and partners are stored.

## Anti-goals
- Existing worlds must not change what they show after the migration.
- Adding a parent or child must never silently create or remove a sibling.

## Approaches
1. Stored sibling links replace the computed siblings; a migration seeds them from today's computed result. Rejected only because it lacks the helper; it is the base of option 3.
2. Manual links on top of computed ones: smallest change, but a wrongly computed sibling cannot be removed. Rejected.
3. As option 1 plus an auto-suggest button: extra UI the user did not ask for. Rejected.

## Design
- Migration `0015_sibling_links.sql`: table `sibling_links(id, entry_a_id, entry_b_id, kind CHECK IN ('full','half','step'), notes)`, both ids reference `entries` with `ON DELETE CASCADE`, `CHECK (entry_a_id <> entry_b_id)`, unique per unordered pair (store with `entry_a_id < entry_b_id`). The same migration inserts a row for every pair `FamilyData::siblings` and `step_siblings` return today (full, half, step), using the existing rules once, in SQL or via a Rust migration step. After it, nothing is computed for display. The old computation survives only as a pure function `suggest_siblings` used by the migration seed and the suggest button.
- Backend (`commands/family.rs`): `FamilyData` gains `siblings: Vec<SiblingLink>`; `siblings()` and `step_siblings()` read it; `aunts_uncles`, `cousins` and `in_laws` call them unchanged. CRUD commands: `create_sibling_link`, `update_sibling_link` (kind, notes), `delete_sibling_link`, `list_entry_sibling_links`; creating an existing pair, a self link, or a link across worlds is an error. `get_family_graph` includes sibling links as edges when walking, and the whole-family option follows them. The module header comment and the editor hint text are updated to say siblings are stored.
- Other places that read family tables get the new table: web-port database/dispatch, backup/export/import, the legacy importer (`legacy.rs`), the audit checks, `adapter.ts`, the site's `tauri-stub.js`, and the TypeScript types.
- Editor (`FamilyEditor.svelte`): a Siblings section listing current siblings with kind, an add control (pick a character, pick full/half/step), and remove. The hint text changes to "Siblings are entered here; grandparents, aunts and uncles, cousins and in-laws are worked out from them and from parents."
- Tree (`family.ts` layout): sibling edges are drawn as a distinct connector between two nodes forced onto the same row. Siblings who share a parent are not double-drawn.
- Tests: Rust tests in `family.rs` rewritten to build sibling links; a migration test that a world with computed siblings gets the same siblings after migrating; TS tests in `family.test.ts` for the layout.

## Constraints
- Runs both as the Tauri desktop app and the in-browser WASM port; both paths must get the new commands and table.
- Existing unrelated uncommitted changes in the working tree (`package.json`, `Cargo.*`, `tauri.conf.json`) are not part of this work.

## Left to the builder
Exact migration mechanism (SQL vs Rust seed), the visual style of the sibling connector, the layout technique for same-row placement, and UI layout of the Siblings section.

## Decisions on questions raised by the builder check (my calls, for the user to check)
- Seeding uses all parent links regardless of chapter range (the as-of filter is off), and a pair gets one row with precedence full over half over step. It reuses the existing functions, so step siblings reached through partnerships are included.
- Migrations run whenever a database is opened, so older backups and books are seeded when opened. The legacy importer, if it creates parent links, must run the same seed afterwards (builder to verify).
- The audit's "no connections" check must count sibling links, so a character connected only by a sibling link is not flagged. No audit check relies on computed siblings.
- The desktop and web-port paths share the migration list in `db/mod.rs` (builder to verify); the Rust seed therefore runs in both.
- If same-row placement conflicts with other layout constraints, the connector is still drawn and no error is shown. Connector style varies lightly by kind (full solid, half dashed, step dotted); builder may adjust.
- Sibling `notes` appear only in the editor.
