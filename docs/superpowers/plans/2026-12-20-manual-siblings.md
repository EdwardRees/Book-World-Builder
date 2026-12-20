# Manual Siblings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Siblings (full, half, step) become stored links the writer sets directly, with a "Suggest from shared parents" helper; aunts/uncles, cousins and in-laws keep being computed, now from those links.

**Architecture:** A new `sibling_links` table (migration 0015, seeded in Rust from today's computed result). `FamilyData` carries the stored links; `siblings()` / `step_siblings()` read them, and the old parent-based rule survives only as the pure `suggested_siblings()` used by the seed and the suggest command. The family graph returns the sibling links among shown people and the layout draws them on one row.

**Tech Stack:** Rust (rusqlite; Tauri desktop and a WASM web build sharing one command table `wf_commands!`), SvelteKit + TypeScript, dagre, vitest.

**Spec:** `docs/superpowers/specs/2026-12-20-manual-siblings-design.md`

## Global Constraints

- Sibling kinds are exactly `full`, `half`, `step`. One row per unordered pair; stored with `entry_a_id < entry_b_id`.
- No chapter range on sibling links (always active, even when "as of chapter" is set).
- Seeding: all parent links regardless of chapter range; one row per pair, precedence full > half > step; reuses the existing rules (step siblings through step-parents and parents' partners included).
- Parents, children and partners storage is unchanged. Grandparents, aunts/uncles, cousins, in-laws stay computed.
- The suggest button only proposes; nothing is added without the writer's confirmation.
- Connector style by kind: full solid, half dashed, step dotted. Sibling `notes` show only in the editor.
- Desktop and web builds must both get the table and the commands (they share `db/mod.rs` MIGRATIONS and `commands/mod.rs`).
- Do not touch the unrelated uncommitted changes in `package.json`, `src-tauri/Cargo.*`, `src-tauri/tauri.conf.json`. Stage files by name, never `git add -A`.
- Rust checks: `cd src-tauri && cargo test`. Frontend: `npm test` and `npm run check`.

## Review Focus

- Motivating case: a character whose parent has a stored sibling but no grandparent shows that sibling as aunt/uncle (Task 2 test).
- A pair entered in reverse order (B then A) is refused as a duplicate, not stored twice (Task 1).
- Self links, links across worlds and links to non-characters are refused with a readable message (Task 1).
- Deleting a character removes its sibling links (cascade) and leaves no dangling edge in the graph (Tasks 1, 3).
- A triangle of sibling links (A-B, B-C, A-C) and a sibling cycle do not loop or double-draw in the whole-family graph or the layout (Tasks 3, 6).
- A sibling link between people at different generations must not throw or hang the layout (Task 6).

---

### Task 1: Table, migration and sibling-link CRUD

**Files:**
- Create: `src-tauri/src/db/migrations/0015_sibling_links.sql`
- Modify: `src-tauri/src/db/mod.rs` (MIGRATIONS list, line ~14)
- Modify: `src-tauri/src/commands/family.rs` (new types and functions, tests in the existing `mod tests`)

**Interfaces:**
- Produces (family.rs):
  - `pub const SIBLING_KINDS: &[&str] = &["full", "half", "step"];`
  - `pub struct SiblingLink { pub id: String, pub entry_a_id: String, pub entry_b_id: String, pub kind: String, pub notes: Option<String> }` (Serialize, Clone, PartialEq, Debug)
  - `pub struct SiblingLinkInput { pub entry_a_id: String, pub entry_b_id: String, pub kind: Option<String> /* default "full" */, pub notes: Option<String> }` (Deserialize)
  - `pub struct SiblingLinkUpdate { pub kind: Option<String>, pub notes: Option<Option<String>> }` (Deserialize, Default; use `double_option` like `FamilyLinkUpdate`)
  - `pub struct EntrySiblingLink { #[serde(flatten)] pub link: SiblingLink, pub other_entry_id: String, pub other_name: String }` (mirrors `EntryFamilyLink`)
  - `pub fn create_sibling_link(conn: &Connection, i: SiblingLinkInput) -> DbResult<SiblingLink>`
  - `pub fn update_sibling_link(conn: &Connection, id: &str, u: SiblingLinkUpdate) -> DbResult<SiblingLink>`
  - `pub fn delete_sibling_link(conn: &Connection, id: &str) -> DbResult<()>` (NotFound if missing)
  - `pub fn list_entry_sibling_links(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntrySiblingLink>>` (ordered by other person's lowercase name, then id)

- [ ] **Step 1: Write failing tests** in `family.rs` tests (use the existing fixture `f.person(name)`):
  - `sibling_link_create_list_update_delete`: create A–B as `full`; `list_entry_sibling_links(A)` and `(B)` both return one row whose `other_name` is the other person; update kind to `half` and notes to `Some(Some("x"))`; delete; second delete is `Err(DbError::NotFound(_))`.
  - `sibling_link_order_is_normalised_and_duplicates_refused`: create (B, A) then (A, B) → second is `Err(DbError::Invalid(_))`; stored row has `entry_a_id < entry_b_id`.
  - `sibling_link_validation`: self link, an entry from another world, a non-character entry, and kind `"cousin"` are each `Err(DbError::Invalid(_))`.
  - `sibling_link_cascades_when_a_person_is_deleted`: delete person A's entry row, `SELECT count(*) FROM sibling_links` is 0.
- [ ] **Step 2: Run** `cd src-tauri && cargo test sibling_link` — Expected: FAIL (items not defined).
- [ ] **Step 3: Add `0015_sibling_links.sql`**: `sibling_links(id TEXT PRIMARY KEY, entry_a_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE, entry_b_id ... same, kind TEXT NOT NULL DEFAULT 'full' CHECK (kind IN ('full','half','step')), notes TEXT, CHECK (entry_a_id < entry_b_id), UNIQUE (entry_a_id, entry_b_id))` plus an index on `entry_b_id`. Register `("0015_sibling_links", include_str!("migrations/0015_sibling_links.sql"))` in `MIGRATIONS`.
- [ ] **Step 4: Implement the four functions** in `family.rs`, reusing `character_world` (same-world and character-only checks, as `create_partnership` does) and `clean_opt` for notes; error text for a duplicate: "They are already recorded as siblings."
- [ ] **Step 5: Run** `cargo test sibling_link` and `cargo test migrations_apply` — Expected: PASS.
- [ ] **Step 6: Commit** `git add src-tauri/src/db src-tauri/src/commands/family.rs && git commit -m "feat(family): sibling_links table and CRUD"`

---

### Task 2: Siblings read from stored links; suggestion function

**Files:**
- Modify: `src-tauri/src/commands/family.rs` (`FamilyData`, `load_family`, `siblings`, `step_siblings`, module header comment, existing tests)

**Interfaces:**
- Consumes: Task 1 `SiblingLink`.
- Produces:
  - `FamilyData` gains `pub sibling_links: Vec<SiblingLink>` (derive Default stays valid).
  - `load_family` fills it with every sibling link whose two ends are in the world, never filtered by `as_of`.
  - `pub fn suggested_siblings(&self, id: &str) -> (Ids, Ids, Ids)`: (full, half, step) computed from parent links and partnerships by the **old** rules (move the current bodies of `siblings` and `step_siblings` here unchanged). Pure; ignores `sibling_links`.
  - `siblings(&self, id) -> (Ids, Ids)` and `step_siblings(&self, id) -> Ids` now return the stored links' other ends, by kind. `aunts_uncles`, `cousins`, `in_laws` are untouched.

- [ ] **Step 1: Write failing tests**:
  - `aunt_uncle_without_a_grandparent` (the motivating case): parent P with child K, no parents recorded for P; create sibling link P–U; assert `aunts_uncles(K)` is `{U}` and `cousins(K)` is the core children of U.
  - `suggested_siblings_follow_the_old_rules`: move the assertions of `full_and_half_siblings`, `unknown_second_parent_still_gives_siblings`, `adoptive_counts_but_step_foster_guardian_do_not_make_siblings` and `step_siblings_come_through_step_parents_and_parents_partners` so they call `suggested_siblings` instead.
  - `stored_links_not_parents_decide_siblings`: two children of the same parent with no sibling link have `siblings()` empty; after `create_sibling_link(.., "half")` the half set contains the other.
  - `step_links_do_not_appear_as_full_or_half` : a `step` link appears only in `step_siblings`.
- [ ] **Step 2: Run** `cargo test --lib family` — Expected: FAIL.
- [ ] **Step 3: Implement** as in Interfaces. Update the module header comment (lines 1-16) to say siblings are stored and the parent-based rule is only a suggestion. In every other existing test that expects computed siblings (cousins, in-laws, relatives, whole-family), call a helper `seed_sibling_links(&f.conn)` (Task 4 defines it; until then write it as a `#[cfg(test)]` local that inserts from `suggested_siblings` and is replaced by the real one in Task 4).
- [ ] **Step 4: Run** `cargo test --lib family` — Expected: all PASS.
- [ ] **Step 5: Commit** `git add src-tauri/src/commands/family.rs && git commit -m "feat(family): siblings come from stored links; old rule becomes suggested_siblings"`

---

### Task 3: Family graph carries and follows sibling links

**Files:**
- Modify: `src-tauri/src/commands/family.rs` (`FamilyGraph`, `get_family_graph`, doc comment above it)
- Modify: `src/lib/types.ts` (add `SiblingKind` and `SiblingLink` exactly as Task 5 lists them, and `sibling_links: SiblingLink[]` on `FamilyGraph`; Task 5 adds the remaining sibling types)

**Interfaces:**
- Consumes: Task 2 `FamilyData.sibling_links`.
- Produces: `FamilyGraph.sibling_links: Vec<SiblingLink>` — links whose both ends are in `nodes`, always serialized.

Rules for who is shown:
- Without `whole_family`: the shown set is unchanged (siblings are not added); `sibling_links` lists links among shown people.
- With `whole_family`: each root (the focus and each ancestor within `up`, at depth `k`) also contributes its stored siblings (any kind) as extra roots at the same `k`, each with their descendants to `k + down`, ranked like the root they came from. A sibling reached by several routes is added once (use the existing `Ids`/rank `min` handling); cycles of sibling links must terminate (one step from each root, no transitive closure).

- [ ] **Step 1: Write failing tests**:
  - `graph_lists_sibling_links_between_shown_people`: focus with a parent and a stored sibling link focus–S where S is not otherwise shown, `whole_family=false`: S is not in `nodes`, `sibling_links` is empty; add S as the focus's partner's child instead (so S is shown) and the link appears.
  - `whole_family_follows_a_parents_stored_sibling`: K's parent P (no grandparent) has stored sibling U with child C; `get_family_graph(K, up=1, down=0, whole_family=true)` contains U and, with `down=1`, C; `sibling_links` contains P–U.
  - `sibling_triangle_terminates`: A–B, B–C, A–C stored; whole-family from A returns each once and three `sibling_links`.
  - `deleted_person_leaves_no_sibling_edge`.
- [ ] **Step 2: Run** `cargo test --lib family` — Expected: FAIL.
- [ ] **Step 3: Implement** in `get_family_graph`; filter `data.sibling_links` to shown people like `links`. Update the doc comment ("Siblings, uncles and cousins are not drawn unless...").
- [ ] **Step 4: Run** `cargo test --lib family` — Expected: PASS.
- [ ] **Step 5: Commit** `git add src-tauri/src/commands/family.rs src/lib/types.ts && git commit -m "feat(family): graph returns and follows sibling links"`

---

### Task 4: Seed migration, suggest command and the audit

**Files:**
- Modify: `src-tauri/src/commands/family.rs`
- Modify: `src-tauri/src/db/mod.rs` (`migrate_to`, as `0002_wiki` is hooked at line ~110)
- Modify: `src-tauri/src/audit/checks.rs:266` (unconnected-character check)

**Interfaces:**
- Consumes: Task 2 `suggested_siblings`.
- Produces:
  - `pub fn seed_sibling_links(conn: &Connection) -> DbResult<usize>`: for every world, load family rows with `as_of = None` and an empty `sibling_links`, call `suggested_siblings` for each character, and `INSERT OR IGNORE` one row per unordered pair with precedence full > half > step. Returns rows added. Idempotent.
  - `pub struct SiblingSuggestion { pub entry_id: String, pub name: String, pub slug: String, pub kind: String }` (Serialize)
  - `pub fn suggest_entry_siblings(conn: &Connection, entry_id: &str) -> DbResult<Vec<SiblingSuggestion>>`: `suggested_siblings` for the entry, minus anyone already linked to it (any kind), sorted by lowercase name then id.
- In `migrate_to`, after executing the SQL of `0015_sibling_links`, call `crate::commands::family::seed_sibling_links(&tx)`.

- [ ] **Step 1: Write failing tests**:
  - In `db/mod.rs` tests: `sibling_seed_runs_when_migrating_an_old_database`: `migrate_to(&conn, 14)`, insert a world, three characters and parent links (two full siblings sharing both parents, one half-sibling sharing one parent) with raw SQL, then `migrate(&conn)`; `sibling_links` holds exactly full(A,B), half(A,C), half(B,C). Re-running `seed_sibling_links` adds 0.
  - `seed_prefers_full_over_half_over_step` (family.rs): a pair that is both half siblings and step siblings is stored once as `half`.
  - `suggestions_exclude_existing_links_and_self`: after creating A–B, `suggest_entry_siblings(A)` no longer lists B but lists C.
  - In `audit` tests (follow the style of existing ones near `audit/mod.rs:468`): a character whose only connection is a sibling link is not reported as unconnected.
- [ ] **Step 2: Run** `cargo test` — Expected: FAIL.
- [ ] **Step 3: Implement** the three items; add `AND NOT EXISTS (SELECT 1 FROM sibling_links s WHERE s.entry_a_id = e.id OR s.entry_b_id = e.id)` to the unconnected check. Replace Task 2's temporary test helper with `seed_sibling_links`.
- [ ] **Step 4: Run** `cd src-tauri && cargo test` — Expected: all PASS.
- [ ] **Step 5: Commit** `git add src-tauri/src && git commit -m "feat(family): seed sibling links from existing parents; suggest command; audit counts sibling links"`

---

### Task 5: Commands and frontend data layer

**Files:**
- Modify: `src-tauri/src/commands/mod.rs` (inside `wf_commands!`, beside `create_family_link_cmd`, ~line 710)
- Modify: `src-tauri/src/lib.rs` (`generate_handler!`, ~line 207)
- Modify: `src/lib/data/make.ts` (~line 209), `src/lib/data/adapter.ts` (~line 307), `src/lib/types.ts`
- Modify: `site/tools/tauri-stub.js` (~line 365-384)
- Test: `src/lib/data/commands.test.ts` (existing registration test must pass; add the five names to a new `it('includes the sibling commands')` as the others do)

**Interfaces:**
- Produces commands: `create_sibling_link_cmd(input: SiblingLinkInput)`, `update_sibling_link_cmd(id, update: SiblingLinkUpdate)`, `delete_sibling_link_cmd(id)`, `list_entry_sibling_links_cmd(entry_id)`, `suggest_entry_siblings_cmd(entry_id)`.
- Produces TS types: `SiblingKind = 'full' | 'half' | 'step'`; `SiblingLink { id; entry_a_id; entry_b_id; kind: SiblingKind; notes: string | null }`; `SiblingLinkInput { entry_a_id; entry_b_id; kind?: SiblingKind; notes?: string | null }`; `SiblingLinkUpdate { kind?: SiblingKind; notes?: string | null }`; `EntrySiblingLink extends SiblingLink { other_entry_id: string; other_name: string }`; `SiblingSuggestion { entry_id; name; slug; kind: SiblingKind }`.
- Produces adapter methods: `createSiblingLink(input)`, `updateSiblingLink(id, update)`, `deleteSiblingLink(id)`, `listEntrySiblingLinks(entryId)`, `suggestEntrySiblings(entryId)`.

- [ ] **Step 1: Write the failing test** in `commands.test.ts` listing the five command names registered (see above), and a Rust dispatch test in the existing dispatch tests (find with `grep -n "dispatch_command" src-tauri/src/*.rs`) calling `create_sibling_link_cmd` then `list_entry_sibling_links_cmd` through `dispatch_command` with camelCase args.
- [ ] **Step 2: Run** `npm test -- commands` and `cd src-tauri && cargo test dispatch` — Expected: FAIL.
- [ ] **Step 3: Implement**: the five command wrappers (each `db.with(|c| family::...)`), the `generate_handler!` entries, the `make.ts` invokers, the adapter interface, the types, and stub handlers in `tauri-stub.js` (in-memory list; `suggest_entry_siblings_cmd` returns `[]`; `get_family_graph_cmd` output gets `sibling_links: []`).
- [ ] **Step 4: Run** `npm test`, `npm run check`, `cd src-tauri && cargo test` — Expected: PASS.
- [ ] **Step 5: Commit** `git add src-tauri/src/commands/mod.rs src-tauri/src/lib.rs src/lib site/tools/tauri-stub.js && git commit -m "feat(family): sibling link commands and data layer"`

---

### Task 6: Tree layout and drawing

**Files:**
- Modify: `src/lib/family.ts` (`baseFamilyLayout` ~line 205, `routeFamily`, `FamilyLayout` type, `isDashed`-style helper)
- Modify: the family page/component that renders connectors (find with `grep -rn "layoutFamily\|\.connectors" src --include=*.svelte`)
- Test: `src/lib/family.test.ts`

**Interfaces:**
- Consumes: `FamilyGraph.sibling_links` (Task 3).
- Produces: `FamilyLayout.siblingLines: SiblingLine[]` where `SiblingLine = { id: string; aId: string; bId: string; kind: SiblingKind; d: string }`, and `export const siblingDash = (k: SiblingKind): string | null` returning `null` (solid) for `full`, `'6 4'` for `half`, `'2 3'` for `step`. Update the test helper `graph()` in `family.test.ts` to take an optional `siblings` argument and default `sibling_links: []`.

Layout rule: for each sibling link whose two people share no parent in the graph, add a zero-size dagre virtual node with edges to both people's units so dagre ranks them together; ignore a link whose two ends are in the same partner cluster. Connectors are drawn from the final card positions (so they follow dragged cards), like partnership lines. Never throw if the link is impossible to honour; the connector is still drawn.

- [ ] **Step 1: Write failing tests** in `family.test.ts`:
  - `parentless siblings sit on the same row`: nodes a, b, kid (a is kid's parent), sibling link a–b; `person(l,'a').y === person(l,'b').y`; `l.siblingLines` has one entry with kind `full` and non-empty `d`.
  - `siblings with a shared parent are not drawn twice`: parent p, children a, b, sibling link a–b: `siblingLines` still lists the link (the connector is the writer's data), and `overlaps(l)` is null.
  - `sibling link across generations does not throw`: a is b's grandparent via two links, plus sibling link a–b: layout returns all people, `overlaps(l)` is null.
  - `sibling triangle lays out`: a–b, b–c, a–c: three siblingLines, same `y` for all (or at minimum no throw and no overlap).
  - `siblingDash`: full → null, half → `'6 4'`, step → `'2 3'`.
- [ ] **Step 2: Run** `npm test -- family` — Expected: FAIL.
- [ ] **Step 3: Implement** in `family.ts` and render `siblingLines` as `<path>` elements with `stroke-dasharray={siblingDash(kind) ?? undefined}`, styled like the partnership lines, in the page component, and include them in the standalone SVG export (`standaloneSvg`) if it draws connectors from the layout.
- [ ] **Step 4: Run** `npm test` and `npm run check` — Expected: PASS.
- [ ] **Step 5: Commit** `git add src/lib && git commit -m "feat(family): draw sibling connectors and rank siblings together"`

---

### Task 7: Siblings section in the family editor, docs and final check

**Files:**
- Modify: `src/lib/components/FamilyEditor.svelte` (hint text line ~148, header comment, new section after Children ~line 187)
- Modify: `CHANGELOG.md` (new entry at the top of the newest section, in the file's existing style), `README.md` if it describes siblings as computed (`grep -n -i sibling README.md`)
- Test: an existing component or wiki test pattern if one covers `FamilyEditor` (`grep -rn FamilyEditor src --include=*.test.ts`); otherwise cover the helpers below in `src/lib/family.test.ts`

**Interfaces:**
- Consumes: adapter methods and types from Task 5. Add to `family.ts`: `export const SIBLING_KINDS: SiblingKind[] = ['full','half','step']` and `export const siblingKindLabel = (k: SiblingKind) => string` returning "Full sibling" / "Half-sibling" / "Step-sibling".

UI (follow the structure of the existing Parents/Children blocks and `run()` error handling):
- "Siblings" `<h4>` listing `EntrySiblingLink`s: name (link to the entry), kind select, Remove button.
- "Add sibling": `EntryPicker` over `candidates` plus a kind select (default Full) and an Add button.
- "Suggest from shared parents" button: calls `suggestEntrySiblings`, shows a checklist (name and kind each), "Add selected" creates the ticked links, "Cancel" closes; empty result says "No people share a parent with them that are not already linked."
- Hint text becomes: "Record parents, children, partners and siblings. Grandparents, aunts and uncles, cousins and in-laws are worked out from these." Update the file's header comment the same way.

- [ ] **Step 1: Write failing tests** for `siblingKindLabel` and `SIBLING_KINDS` in `family.test.ts`.
- [ ] **Step 2: Run** `npm test -- family` — Expected: FAIL.
- [ ] **Step 3: Implement** the helpers and the editor section; add the CHANGELOG entry (what changed, what was checked, and "Not yet tried in the desktop app window or on macOS" unless it has been).
- [ ] **Step 4: Verify the whole thing**: `cd src-tauri && cargo test`, `npm test`, `npm run check`. Then run the app in the browser build (use the `run` skill) with a character that has a parent with no recorded parents: add a sibling to the parent, confirm the sibling shows as the character's aunt/uncle on the entry page and as a connected card on the Family tree, try "Suggest from shared parents", and open a database made before this change to confirm its siblings are still there. Expected: all pass; report anything not checked.
- [ ] **Step 5: Commit** `git add src/lib CHANGELOG.md README.md && git commit -m "feat(family): siblings section in the family editor"`
