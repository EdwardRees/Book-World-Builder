<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { assetUrl, pickAndImport } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import Editor from '$lib/components/Editor.svelte';
  import Connections from '$lib/components/Connections.svelte';
  import FamilyEditor from '$lib/components/FamilyEditor.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { wikiHref } from '$lib/wiki';
  import InfoboxForm from '$lib/components/InfoboxForm.svelte';
  import LifeDates from '$lib/components/LifeDates.svelte';
  import TagEditor from '$lib/components/TagEditor.svelte';
  import BookStates from '$lib/components/BookStates.svelte';
  import Knows from '$lib/components/Knows.svelte';
  import { resolveTemplate, templatesForType, allTemplates, templateFor } from '$lib/templates';
  import type { WikiTarget } from '$lib/wiki/suggest';
  import { ENTRY_TYPES, chapterRefLabel, collisionMessage, groupByBook } from '$lib/world';
  import type {
    AliasKind, AliasUpdate, Appearance, Asset, BookState, BookSummary, CharacterKnowledge, Entry, EntryBoardRef, EntryMaps, EntrySummary, EntryType, EntryUpdate, Fact, KnowledgeEdit, PlaceRef, TemplateRecord, WorldChapter
  } from '$lib/types';

  let {
    entryId,
    allEntries,
    onchanged,
    ondeleted
  }: {
    entryId: string;
    allEntries: EntrySummary[];
    /** Called after any change that may affect the list (name, type, collisions). */
    onchanged: () => void;
    ondeleted: () => void;
  } = $props();

  const KINDS: AliasKind[] = ['alias', 'nickname', 'title', 'former'];

  let entry = $state<Entry | null>(null);
  let appearances = $state<Appearance[]>([]);
  const appearanceGroups = $derived(groupByBook(appearances));
  let error = $state<string | null>(null);
  let tab = $state<'notes' | 'body'>('notes');
  let confirmDelete = $state(false);
  let profile = $state<{ asset: Asset; url: string | null } | null>(null);
  let imageBusy = $state(false);
  let mapLinks = $state<EntryMaps>({ maps: [], items: [] });
  let boardRefs = $state<EntryBoardRef[]>([]);
  let books = $state<BookSummary[]>([]);
  let bookStates = $state<BookState[]>([]);
  /** Story lens data, loaded for characters only (and never allowed to break the page). */
  let knowRecords = $state<CharacterKnowledge[]>([]);
  let knowFacts = $state<Fact[]>([]);
  let knowChapters = $state<WorldChapter[]>([]);
  const mentionCounts = $derived.by(() => {
    const out: Record<string, number> = {};
    for (const a of appearances) out[a.book_id] = (out[a.book_id] ?? 0) + a.mention_count;
    return out;
  });
  let customTemplates = $state<TemplateRecord[]>([]);
  /** Names and aliases a [[wiki link]] can point at. */
  let targets = $state<WikiTarget[]>([]);
  /** Bumped when the body is changed from outside the editor, so the editor reloads it. */
  let bodyVersion = $state(0);

  let newAlias = $state('');
  let newKind = $state<AliasKind>('alias');
  let newCase = $state(false);
  let newAmbiguous = $state(false);

  let pending: { field: 'notes' | 'body'; json: string } | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const template = $derived(
    entry ? resolveTemplate(entry.template_ref, entry.type, entry.subtype, customTemplates) : null
  );
  const defaultTemplate = $derived(entry ? templateFor(entry.type, entry.subtype) : null);
  const ownTemplates = $derived(entry ? templatesForType(entry.type, customTemplates) : []);
  const otherTemplates = $derived(entry ? allTemplates(customTemplates).filter((t) => t.type !== entry!.type) : []);
  const parentOptions = $derived(allEntries.filter((e) => e.id !== entryId));
  /** A place can only sit inside another place, and never inside itself or anything it contains. */
  const placeParentOptions = $derived.by(() => {
    const parentOf = new Map(allEntries.map((e) => [e.id, e.parent_id]));
    const inside = (id: string) => {
      for (let cur = parentOf.get(id) ?? null, n = 0; cur && n < 1000; cur = parentOf.get(cur) ?? null, n++) if (cur === entryId) return true;
      return false;
    };
    return allEntries.filter((e) => e.type === 'place' && e.id !== entryId && !inside(e.id));
  });
  /** Outermost place first, ending with this entry. */
  let crumbs = $state<PlaceRef[]>([]);
  $effect(() => {
    void entry?.parent_id; void entry?.type;
    if (!entry || entry.type !== 'place') { crumbs = []; return; }
    let live = true;
    data.placeBreadcrumb(entryId).then((c) => { if (live) crumbs = c; }, () => { if (live) crumbs = []; });
    return () => { live = false; };
  });

  async function load() {
    try {
      entry = await data.getEntry(entryId);
      appearances = await data.entryAppearances(entryId);
      mapLinks = await data.mapsForEntry(entryId);
      boardRefs = await data.boardsForEntry(entryId);
      bookStates = await data.listEntryBookStates(entryId);
      customTemplates = await data.listTemplates(entry.world_id);
      books = await data.listBooks(entry.world_id);
      await loadTargets(entry.world_id);
    } catch (e) {
      error = String(e);
    }
    await loadKnowledge();
  }
  async function loadKnowledge() {
    if (entry?.type !== 'character') return;
    try {
      [knowRecords, knowFacts, knowChapters] = await Promise.all([data.listEntryKnowledge(entryId), data.listFacts(entry.world_id), data.listWorldChapters(entry.world_id)]);
    } catch {
      knowRecords = []; knowFacts = []; knowChapters = [];
    }
  }
  onMount(load);

  async function loadTargets(worldId: string) {
    const rows = await data.listWorldAliases(worldId);
    targets = rows.map((r) => ({ entryId: r.entry_id, name: r.name, text: r.alias, type: r.type }));
  }

  // Profile image: metadata plus a display URL, refetched when the entry's image changes.
  $effect(() => {
    const id = entry?.profile_asset_id ?? null;
    if (!id) { profile = null; return; }
    let live = true;
    (async () => {
      try {
        const asset = await data.getAsset(id);
        const url = await assetUrl(id).catch(() => null);
        if (live) profile = { asset, url };
      } catch {
        if (live) profile = null;
      }
    })();
    return () => { live = false; };
  });

  /** Sets (or clears, with null) the profile image; an image nothing else uses is then deleted. */
  async function setProfile(pick: boolean) {
    if (!entry) return;
    imageBusy = true;
    error = null;
    const old = entry.profile_asset_id;
    try {
      let next: string | null = null;
      if (pick) {
        const asset = await pickAndImport(entry.world_id);
        if (!asset) return;
        next = asset.id;
      }
      if (next === old) return;
      await apply(() => data.updateEntry(entryId, { profile_asset_id: next }));
      if (old && !error) await data.deleteAsset(old, false).catch(() => {});
    } catch (e) {
      error = String(e);
    } finally {
      imageBusy = false;
    }
  }

  async function saveAlt(e: Event) {
    if (!profile) return;
    const v = (e.currentTarget as HTMLInputElement).value;
    try {
      profile = { ...profile, asset: await data.updateAssetAlt(profile.asset.id, v) };
    } catch (err) {
      error = String(err);
    }
  }

  async function flush() {
    if (timer) clearTimeout(timer);
    timer = null;
    const p = pending;
    pending = null;
    if (!p) return;
    try {
      const e = await data.updateEntry(entryId, { [p.field]: p.json });
      if (entry) entry[p.field] = e[p.field];
    } catch (err) {
      error = String(err);
    }
  }
  onDestroy(() => void flush());

  function queue(field: 'notes' | 'body', json: string) {
    pending = { field, json };
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void flush(), 800);
  }

  async function switchTab(t: 'notes' | 'body') {
    await flush();
    tab = t;
  }

  /** Runs an update and refreshes derived views. */
  async function apply(fn: () => Promise<Entry>, refreshAppearances = false) {
    error = null;
    try {
      entry = await fn();
      if (refreshAppearances) appearances = await data.entryAppearances(entryId);
      void loadTargets(entry.world_id).catch(() => {}); // a rename or alias change alters what links resolve to
      onchanged();
    } catch (e) {
      error = String(e);
      // resync so inputs don't show a rejected value
      try { entry = await data.getEntry(entryId); } catch {}
    }
  }

  async function saveBookState(bookId: string, d: { role: string; status: string; summary: string }) {
    const saved = await data.upsertBookState(entryId, bookId, { role: d.role || null, status: d.status || null, summary: d.summary || null });
    bookStates = [...bookStates.filter((s) => s.book_id !== bookId), saved];
  }
  async function addKnowledge(factId: string, edit: KnowledgeEdit) {
    await data.createKnowledge(factId, entryId, edit);
    knowRecords = await data.listEntryKnowledge(entryId);
    knowFacts = await data.listFacts(entry!.world_id);
  }
  async function updateKnowledge(id: string, edit: KnowledgeEdit) {
    await data.updateKnowledge(id, edit);
    knowRecords = await data.listEntryKnowledge(entryId);
  }
  async function deleteKnowledge(id: string) {
    await data.deleteKnowledge(id);
    knowRecords = knowRecords.filter((r) => r.record.id !== id);
  }
  async function clearBookState(bookId: string) {
    await data.deleteBookState(entryId, bookId);
    bookStates = bookStates.filter((s) => s.book_id !== bookId);
  }

  /** Re-reads the entry after something outside the infobox changed its fields (structured life dates). */
  async function reloadEntry() {
    try { entry = await data.getEntry(entryId); } catch (e) { error = String(e); }
  }

  const update = (u: EntryUpdate, refresh = false) => apply(() => data.updateEntry(entryId, u), refresh);

  function textInput(field: 'name' | 'subtype' | 'summary', e: Event) {
    const v = (e.currentTarget as HTMLInputElement | HTMLTextAreaElement).value;
    if (field === 'name') {
      if (v.trim() === entry?.name) return;
      void update({ name: v }, true);
    } else {
      void update({ [field]: v.trim() === '' ? null : v });
    }
  }

  /** Adds a heading for each of the template's sections that the wiki text doesn't have yet. */
  async function addSectionHeadings() {
    if (!entry || !template) return;
    await flush();
    let doc: { type: string; content?: { type: string; attrs?: object; content?: { type: string; text?: string }[] }[] };
    try { doc = JSON.parse(entry.body); } catch { doc = { type: 'doc' }; }
    if (doc?.type !== 'doc') doc = { type: 'doc' };
    const content = doc.content ?? [];
    const have = new Set(content.filter((n) => n.type === 'heading').map((n) => (n.content ?? []).map((c) => c.text ?? '').join('').trim().toLowerCase()));
    for (const sec of template.sections) {
      if (have.has(sec.title.trim().toLowerCase())) continue;
      content.push({ type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: sec.title }] }, { type: 'paragraph' });
    }
    await update({ body: JSON.stringify({ type: 'doc', content }) });
    tab = 'body';
    bodyVersion++;
  }

  const alias = (id: string, u: AliasUpdate) => apply(() => data.updateAlias(id, u), true);

  async function addAlias(e: SubmitEvent) {
    e.preventDefault();
    if (!newAlias.trim()) return;
    await apply(() => data.addAlias(entryId, newAlias, newKind, newCase, newAmbiguous), true);
    if (!error) { newAlias = ''; newCase = false; newAmbiguous = false; newKind = 'alias'; }
  }

  async function remove() {
    try {
      await flush();
      await data.deleteEntry(entryId);
      ondeleted();
    } catch (e) {
      error = String(e);
    }
  }

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }
</script>

{#if entry}
  <article aria-label="Entry: {entry.name}">
    {#if error}<div class="err" role="alert">{error}</div>{/if}

    <div class="row">
      <label class="grow">Name
        <input value={entry.name} onchange={(e) => textInput('name', e)} required />
      </label>
      <label>Type
        <select value={entry.type} onchange={(e) => update({ type: e.currentTarget.value as EntryType })}>
          {#each ENTRY_TYPES as t}<option value={t.type}>{t.label}</option>{/each}
        </select>
      </label>
      <label>Subtype
        <input value={entry.subtype ?? ''} onchange={(e) => textInput('subtype', e)} placeholder="e.g. city, house" />
      </label>
    </div>

    {#if entry}<p class="hint"><a href="/wiki/{encodeURIComponent(entry.slug)}">View wiki page</a></p>{/if}

    <div class="sumrow">
    <label class="block sumtext">Summary
      <textarea rows="8" value={entry.summary ?? ''} onchange={(e) => textInput('summary', e)}
                placeholder="One or two sentences for lists and the wiki."></textarea>
    </label>

    <section class="profile" aria-labelledby="img-h">
      <h3 id="img-h">Image</h3>
      <div class="pcol">
        {#if profile?.url}
          <img src={profile.url} alt={profile.asset.alt_text} class="thumb" />
        {:else if profile}
          <div class="thumb ph" role="img" aria-label="Image unavailable">?</div>
        {/if}
        <div class="pctl">
          {#if profile}
            <label>Alt text (required for export)
              <input value={profile.asset.alt_text} onchange={saveAlt} placeholder="Describe the image for screen readers" />
            </label>
            {#if !profile.asset.alt_text.trim()}
              <p class="warn" role="status"><span aria-hidden="true">⚠</span> Add alt text so this image can be exported accessibly.</p>
            {/if}
          {/if}
          <div class="prow">
            <button type="button" disabled={imageBusy} onclick={() => setProfile(true)}>{profile ? 'Replace image…' : 'Choose image…'}</button>
            {#if profile}<button type="button" disabled={imageBusy} onclick={() => setProfile(false)}>Remove image</button>{/if}
          </div>
        </div>
      </div>
    </section>
    </div>

    {#if entry.type === 'place'}
      <div class="block parentplace">
        <EntryPicker label="Inside (parent place)" entries={placeParentOptions} value={entry.parent_id}
                     onchange={(id) => update({ parent_id: id })} placeholder="None (a top-level place)" />
        {#if crumbs.length > 1}
          <nav aria-label="Location of {entry.name}" class="crumbs">
            {#each crumbs as c, i (c.id)}
              {#if i > 0}<span aria-hidden="true"> › </span>{/if}
              {#if i < crumbs.length - 1}<a href={wikiHref(c.slug)}>{c.name}</a>{:else}<span aria-current="location">{c.name}</span>{/if}
            {/each}
          </nav>
        {:else}
          <p class="hint">A top-level place: not inside any other place.</p>
        {/if}
      </div>
    {:else}
      <label class="block">Parent
        <select value={entry.parent_id ?? ''}
                onchange={(e) => update({ parent_id: e.currentTarget.value || null })}>
          <option value="">None</option>
          {#each parentOptions as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select>
      </label>
    {/if}

    <section aria-labelledby="tpl-h">
      <h3 id="tpl-h">Details</h3>
      <label class="block">Template
        <select value={entry.template_ref ?? ''} onchange={(e) => update({ template_ref: e.currentTarget.value || null })}>
          <option value="">Default{defaultTemplate ? ` (${defaultTemplate.name})` : ' (no details)'}</option>
          {#if ownTemplates.length}
            <optgroup label="For {ENTRY_TYPES.find((t) => t.type === entry!.type)?.plural.toLowerCase()}">
              {#each ownTemplates as t (t.id)}<option value={t.id}>{t.name}{t.builtin ? '' : ' (yours)'}</option>{/each}
            </optgroup>
          {/if}
          {#if otherTemplates.length}
            <optgroup label="Other types">
              {#each otherTemplates as t (t.id)}<option value={t.id}>{t.name}{t.builtin ? '' : ' (yours)'}</option>{/each}
            </optgroup>
          {/if}
        </select>
      </label>
      <p class="hint">Changing the template never deletes anything you filled in. <a href="/world/templates">Manage templates</a></p>
      {#if entry.type === 'character'}
        <LifeDates entryId={entry.id} worldId={entry.world_id} onchanged={reloadEntry} />
      {/if}
      {#if template}
        <InfoboxForm {template} fields={entry.fields} {allEntries} onchange={(f) => update({ fields: f })} />
        {#if template.sections.length}
          <details class="prompts">
            <summary>Questions to answer in the wiki text</summary>
            <ul>
              {#each template.sections as sec}
                <li><strong>{sec.title}</strong>{#if sec.prompt}: {sec.prompt}{/if}</li>
              {/each}
            </ul>
            <button type="button" onclick={addSectionHeadings}>Add these as headings in the wiki text</button>
          </details>
        {/if}
      {/if}
    </section>

    <TagEditor {entryId} worldId={entry.world_id} />

    <section aria-labelledby="aliases-h">
      <h3 id="aliases-h">Names and aliases</h3>
      <p class="hint">The scanner counts these in your chapters. Mark an alias ambiguous if more than one character uses it; ambiguous aliases are left out of counts and listed for review.</p>
      <ul class="aliases">
        {#each entry.aliases as a (a.id)}
          <li>
            <div class="arow">
              <input aria-label="Alias text" value={a.alias} readonly={a.kind === 'primary'}
                     title={a.kind === 'primary' ? 'Rename the entry to change its primary alias' : undefined}
                     onchange={(e) => alias(a.id, { alias: e.currentTarget.value })} />
              {#if a.kind === 'primary'}
                <span class="badge">primary</span>
              {:else}
                <select aria-label="Alias kind" value={a.kind}
                        onchange={(e) => alias(a.id, { kind: e.currentTarget.value as AliasKind })}>
                  {#each KINDS as k}<option value={k}>{k}</option>{/each}
                </select>
              {/if}
              <label class="chk"><input type="checkbox" checked={a.case_sensitive}
                     onchange={(e) => alias(a.id, { case_sensitive: e.currentTarget.checked })} /> Case-sensitive</label>
              <label class="chk"><input type="checkbox" checked={a.ambiguous}
                     onchange={(e) => alias(a.id, { ambiguous: e.currentTarget.checked })} /> Ambiguous</label>
              <button type="button" disabled={a.kind === 'primary'}
                      aria-label="Delete alias {a.alias}"
                      onclick={() => apply(() => data.deleteAlias(a.id), true)}>Delete</button>
            </div>
            {#if a.collisions.length}
              <p class="warn" role="status">
                <span aria-hidden="true">⚠</span> {collisionMessage([...new Set(a.collisions.map((c) => c.entry_name))])}
              </p>
            {/if}
          </li>
        {/each}
      </ul>
      <form class="arow add" onsubmit={addAlias}>
        <input aria-label="New alias" bind:value={newAlias} placeholder="Add an alias, e.g. the Ferrywoman" />
        <select aria-label="New alias kind" bind:value={newKind}>
          {#each KINDS as k}<option value={k}>{k}</option>{/each}
        </select>
        <label class="chk"><input type="checkbox" bind:checked={newCase} /> Case-sensitive</label>
        <label class="chk"><input type="checkbox" bind:checked={newAmbiguous} /> Ambiguous</label>
        <button type="submit">Add alias</button>
      </form>
    </section>

    <Connections {entryId} entryType={entry.type} worldId={entry.world_id} {allEntries} />

    {#if entry.type === 'character'}
      <FamilyEditor {entryId} worldId={entry.world_id} {allEntries} />
    {/if}

    <section aria-labelledby="app-h">
      <h3 id="app-h">Appears in chapters</h3>
      {#if appearances.length === 0}
        <p class="hint">Not mentioned yet. Mentions update when you save a chapter.</p>
      {:else}
        {#each appearanceGroups as g (g.book_id)}
          {#if appearanceGroups.length > 1}<h4 class="book-h">{g.book_title}</h4>{/if}
          <ul class="appears">
            {#each g.items as a (a.chapter_id)}
              <li>
                <button type="button" class="link" onclick={() => openChapter(a.chapter_id)}>{chapterRefLabel(a)}</button>
                <span class="count">{a.mention_count} {a.mention_count === 1 ? 'mention' : 'mentions'}</span>
              </li>
            {/each}
          </ul>
        {/each}
      {/if}
    </section>

    {#if books.length}
      <BookStates {books} states={bookStates} {mentionCounts} onsave={saveBookState} onclear={clearBookState} />
    {/if}

    {#if entry.type === 'character'}
      <Knows entryId={entry.id} entryName={entry.name} records={knowRecords} facts={knowFacts} chapters={knowChapters}
        onadd={addKnowledge} onupdate={updateKnowledge} ondelete={deleteKnowledge} />
    {/if}

    {#if entry.type === 'place' || mapLinks.maps.length || mapLinks.items.length}
      <section aria-labelledby="maps-h">
        <h3 id="maps-h">On the map</h3>
        {#if mapLinks.maps.length === 0 && mapLinks.items.length === 0}
          <p class="hint">Not on any map yet. Attach a map to this place, or link a pin or region to it, in the <a href="/atlas">Atlas</a>.</p>
        {/if}
        {#if mapLinks.maps.length}
          <ul class="appears" aria-label="Maps of this place">
            {#each mapLinks.maps as m (m.id)}
              <li><a href="/atlas?map={m.id}">Map: {m.name}</a></li>
            {/each}
          </ul>
        {/if}
        {#if mapLinks.items.length}
          <ul class="appears" aria-label="Pins, regions and paths for this entry">
            {#each mapLinks.items as i (i.item_id)}
              <li>
                <a href="/atlas?map={i.map_id}&item={i.item_id}">{i.label || `Unnamed ${i.kind}`}</a>
                <span class="count">{i.kind} on {i.map_name}</span>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}

    {#if boardRefs.length}
      <section aria-labelledby="boards-h">
        <h3 id="boards-h">On boards</h3>
        <ul class="appears" aria-label="Boards that include this entry">
          {#each boardRefs as b (b.id)}
            <li><a href="/boards?board={encodeURIComponent(b.id)}">{b.name}</a></li>
          {/each}
        </ul>
      </section>
    {/if}

    <section aria-label="Notes and body">
      <div class="tabs" role="group" aria-label="Rich text">
        <button type="button" aria-pressed={tab === 'notes'} onclick={() => switchTab('notes')}>Private notes</button>
        <button type="button" aria-pressed={tab === 'body'} onclick={() => switchTab('body')}>Wiki body</button>
      </div>
      {#key `${tab}:${bodyVersion}`}
        <div class="ed">
          <Editor compact
                  wikiLinks={tab === 'body' ? { targets: () => targets } : undefined}
                  label={tab === 'notes' ? 'Private notes' : 'Wiki text (type [[ to link to another entry)'}
                  content={tab === 'notes' ? entry.notes : entry.body}
                  onchange={(json) => queue(tab, json)} />
        </div>
      {/key}
    </section>

    <section class="danger">
      {#if confirmDelete}
        <span>Delete “{entry.name}” and its aliases?{boardRefs.length ? ` Its card will also be removed from ${boardRefs.length === 1 ? 'one board' : `${boardRefs.length} boards`}.` : ''} This can't be undone.</span>
        <button type="button" onclick={remove}>Yes, delete</button>
        <button type="button" onclick={() => (confirmDelete = false)}>Cancel</button>
      {:else}
        <button type="button" onclick={() => (confirmDelete = true)}>Delete entry…</button>
      {/if}
    </section>
  </article>
{:else if error}
  <div class="err" role="alert">{error}</div>
{:else}
  <p class="hint pad">Loading…</p>
{/if}

<style>
  article { display: flex; flex-direction: column; gap: 0.9rem; padding: 1rem 1.25rem 3rem; max-width: 52rem; }
  .row { display: flex; gap: 0.75rem; flex-wrap: wrap; align-items: end; }
  .grow { flex: 1; min-width: 10rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.block { display: flex; }
  input:not([type='checkbox']), select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  textarea { resize: vertical; font-family: inherit; }
  input[readonly] { color: var(--muted); }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0.15rem 0 0.5rem; }
  .parentplace { display: flex; flex-direction: column; gap: 0.3rem; max-width: 24rem; }
  .crumbs { font-size: 0.9rem; color: var(--muted); }
  .crumbs a { color: var(--accent); }
  .pad { padding: 1rem; }
  .prompts { font-size: 0.9rem; }
  .prompts ul { margin: 0.4rem 0; padding-left: 1.2rem; list-style: disc; }
  .prompts li { margin-bottom: 0.25rem; }
  .hint a { color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; }
  .aliases li { margin-bottom: 0.5rem; }
  .arow { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .arow > input:not([type='checkbox']) { flex: 1; min-width: 9rem; }
  .arow.add { margin-top: 0.5rem; }
  .chk { flex-direction: row; align-items: center; gap: 0.3rem; color: var(--fg); }
  .badge { font-size: 0.75rem; padding: 0.1rem 0.5rem; border-radius: 999px; background: var(--accent-soft); border: 1px solid var(--accent); }
  .warn { margin: 0.25rem 0 0; padding: 0.35rem 0.6rem; border-left: 3px solid var(--accent); background: var(--accent-soft); font-size: 0.85rem; }
  .prow { display: flex; gap: 0.75rem; align-items: flex-start; flex-wrap: wrap; }
  .pctl { display: flex; flex-direction: column; gap: 0.4rem; flex: 1; min-width: 12rem; }
  /* Summary on the left, a larger image preview and its controls on the right; stacks on narrow widths. */
  .sumrow { display: grid; grid-template-columns: minmax(0, 1fr) minmax(12rem, 18rem); gap: 1rem; align-items: start; }
  .sumtext textarea { width: 100%; }
  .pcol { display: flex; flex-direction: column; gap: 0.6rem; }
  .pcol .thumb { width: 100%; height: auto; max-height: 24rem; object-fit: contain; }
  .pcol .thumb.ph { aspect-ratio: 3 / 4; height: auto; font-size: 2rem; }
  @media (max-width: 760px) { .sumrow { grid-template-columns: minmax(0, 1fr); } }
  .thumb { width: 7rem; height: 7rem; object-fit: cover; border-radius: calc(var(--radius) * 1.5); border: 1px solid var(--divider); background: var(--surface); }
  .thumb.ph { display: flex; align-items: center; justify-content: center; color: var(--muted); }
  .appears li { display: flex; gap: 0.75rem; align-items: baseline; padding: 0.15rem 0; }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .count { color: var(--muted); font-size: 0.8rem; }
  .book-h { margin: 0.5rem 0 0.15rem; font-size: 0.85rem; color: var(--muted); font-weight: 600; }
  .appears a, .hint a { color: var(--accent); }
  .tabs { display: flex; gap: 0.25rem; margin-bottom: 0.4rem; }
  .tabs button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  .ed { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); overflow: hidden; display: flex; flex-direction: column; }
  .ed :global(.editor) { border-bottom: none; }
  .danger { display: flex; gap: 0.5rem; align-items: center; margin-top: 1rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
</style>
