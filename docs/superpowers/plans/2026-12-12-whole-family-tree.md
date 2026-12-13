# Whole Family Tree Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A "Whole family" option on the Family page that adds siblings, aunts/uncles, cousins, nieces/nephews and their partners/children.

**Architecture:** `get_family_graph` gains a `whole_family` flag that adds each shown ancestor's descendants (to the focus generation + descendant setting), with a 150-person cap and a `truncated_from` count. The page adds a checkbox and a cap note.

**Tech Stack:** Rust (`src-tauri/src/commands/family.rs`, `mod.rs`), Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-12-whole-family-tree-design.md`

## Global Constraints
- Default off: with `whole_family=false` the result is byte-identical to today (all existing family tests unchanged).
- Rule: with whole_family, for an ancestor at k steps above the focus (1..=ancestors), include its descendants (any link kind) to depth k + descendants (capped by MAX_GENERATIONS), plus partners of everyone shown and the other parent of each included descendant (existing rules); `include_spouse_families` still applies on top.
- Cap: 150 people. Keep the focus first, then nearest by (ancestor steps, descent steps), ties by lowercase name then id; keep partners/co-parents of kept people with them (so the cap may be exceeded slightly by couples; spec allows). `FamilyGraph.truncated_from: Option<usize>` = total before the cap, only when capped, else None; TS `truncated_from?: number | null`.
- Command: `get_family_graph_cmd` gains `whole_family: bool` as `#[serde(default)]`-style optional arg named `wholeFamily` in camelCase (old callers that omit it get false); registered once in `wf_commands!`/`lib.rs` as now. TS adapter: `getFamilyGraph(entryId, ancestors, descendants, includeSpouseFamilies, wholeFamily = false, asOfChapterId = null)` (new param before `asOfChapterId`; update every caller and test).
- Layout, pinning, outline, export, story-point slider unchanged. The browser build needs `src-tauri/web-tests/build.sh web` before checking.

## Review Focus
- Adoptive/step links and a person who is both cousin and in-law: shown once, no duplicate cards.
- Cycles or a character who is their own ancestor in bad data: no infinite loop (existing generation caps).
- Divorced/ended partnerships and the as-of-chapter slider: still filter correctly with the bigger graph.
- 150-cap on a very large family: stays fast; note shown; focus always kept.
- whole_family with ancestors=0: just the focus's own descendants (no change from today besides partners).

### Task 1: Backend whole-family inclusion and cap
**Files:** Modify `src-tauri/src/commands/family.rs` (get_family_graph, FamilyGraph struct, tests), `src-tauri/src/commands/mod.rs` (`get_family_graph_cmd`), any Rust caller of `get_family_graph`; TS types `FamilyGraph.truncated_from?`.
**Produces:** `get_family_graph(conn, entry_id, ancestors, descendants, include_spouse_families, whole_family: bool, as_of)`.
- [ ] Failing Rust tests (use the existing test family fixture in family.rs): ancestors=2,descendants=0 whole_family shows siblings, aunts/uncles and cousins that are absent when off; descendants=1 adds nieces/nephews; partners of aunts/uncles included; adoptive/step child included; off = unchanged; cap: a synthetic family of >150 people returns the focus, `truncated_from = Some(total)`, nearest first; no duplicates.
- [ ] Implement per Global Constraints; update the command (camelCase `wholeFamily`, default false) and all Rust callers/tests.
- [ ] `cargo test`, `pnpm check`. Commit.

### Task 2: Adapter and Family page option
**Files:** Modify `src/lib/data/adapter.ts`, `src/lib/data/make.ts`, `src/routes/family/+page.svelte`, any other `getFamilyGraph` caller and its tests (grep), `src/lib/types.ts`; tests in `src/routes/family/` and `src/lib/data` command tests.
- [ ] Failing tests: the page's checkbox "Whole family" (unchecked by default) passes `wholeFamily=true` to `getFamilyGraph` when checked and reloads; the dispatch arg name is `wholeFamily`; with `truncated_from` set the page shows "Showing the nearest 150 of N people" in the summary status line; unchecked/absent shows nothing extra.
- [ ] Implement: `wholeFamily` state beside `spouseFamilies`, checkbox label "Whole family" (placed next to "Include spouses’ families"), in the effect's dependencies; adapter signature per Global Constraints; cap note.
- [ ] `pnpm check`, full `pnpm test`. Commit.

### Task 3: Layout sanity on a big family
**Files:** `src/lib/family.test.ts` (and `family.ts` only if a defect is found).
- [ ] Add a test building a wide graph (grandparents, 3 aunts/uncles with partners, 6 cousins, 2 siblings, a nephew, one adoptive link, one ended partnership) and assert `layoutFamily` places every person once without overlapping cards in the same generation row and that every link has a route; fix any defect found in `family.ts` with a failing test first.
- [ ] `pnpm check`, full `pnpm test`. Commit.
