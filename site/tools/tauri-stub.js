/*
 * Browser stand-in for the Tauri backend, used only to take the landing-page screenshots.
 *
 * It installs window.__TAURI_INTERNALS__ before the app starts, so every `invoke()` the real Svelte
 * components make is answered from the invented sample world below ("Veyra": original names and prose).
 * Nothing here touches a real database. Commands the screens do not need return an empty value and are
 * listed in window.__wfMissing so the capture script can report them.
 *
 * Inject with page.addInitScript({ path: 'site/tools/tauri-stub.js' }) (see capture.mjs).
 */
(() => {
  const W = 'w1';
  const B = 'b1';
  const NOW = '2026-11-20T18:42:00Z';
  const clone = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));

  // ---------------------------------------------------------------- images (generated, not photographs)
  const PALETTES = {
    ysolde: ['#2f4f6f', '#e8b86a', '#f4e6cf'],
    corvin: ['#4a3b52', '#d98e5f', '#efe2d2'],
    thessaly: ['#5b2a3c', '#d6b36a', '#f1e4dc'],
    lantern: ['#1d3b4a', '#ffc83d', '#cfe6ea']
  };
  function portraitSvg(key, w = 640, h = 800) {
    const [bg, accent, skin] = PALETTES[key] || PALETTES.ysolde;
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${bg}"/><stop offset="1" stop-color="#0f1a24"/></linearGradient>
<radialGradient id="s" cx="0.5" cy="0.3" r="0.6"><stop offset="0" stop-color="${accent}" stop-opacity="0.55"/><stop offset="1" stop-color="${accent}" stop-opacity="0"/></radialGradient></defs>
<rect width="${w}" height="${h}" fill="url(#g)"/><rect width="${w}" height="${h}" fill="url(#s)"/>
<g fill="none" stroke="${accent}" stroke-opacity="0.35" stroke-width="3"><path d="M0 640 Q160 600 320 640 T640 640"/><path d="M0 690 Q160 650 320 690 T640 690"/><path d="M0 740 Q160 700 320 740 T640 740"/></g>
<path d="M120 800 C130 620 230 560 320 560 C410 560 510 620 520 800 Z" fill="${accent}" opacity="0.9"/>
<path d="M270 540 L370 540 L360 600 L280 600 Z" fill="${skin}"/>
<ellipse cx="320" cy="400" rx="108" ry="132" fill="${skin}"/>
<path d="M205 395 C190 250 260 200 330 205 C410 210 450 280 436 400 C420 330 380 300 320 300 C260 300 225 330 205 395 Z" fill="#241a1a"/>
<path d="M214 400 C190 470 205 560 240 600 C220 520 226 460 232 410 Z" fill="#241a1a"/>
<circle cx="278" cy="410" r="9" fill="#241a1a"/><circle cx="362" cy="410" r="9" fill="#241a1a"/>
<path d="M290 470 Q320 490 350 470" fill="none" stroke="#8a4b3a" stroke-width="6" stroke-linecap="round"/>
</svg>`;
  }
  function lanternSvg(w = 500, h = 400) {
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1d3b4a"/><stop offset="1" stop-color="#0f1a24"/></linearGradient></defs>
<rect width="${w}" height="${h}" fill="url(#g)"/>
<circle cx="250" cy="150" r="110" fill="#ffc83d" opacity="0.18"/><circle cx="250" cy="150" r="60" fill="#ffc83d" opacity="0.3"/>
<rect x="228" y="150" width="44" height="190" fill="#e9dfcf"/><rect x="218" y="120" width="64" height="34" fill="#c97b4a"/>
<path d="M232 120 L250 84 L268 120 Z" fill="#8a3b2a"/><circle cx="250" cy="136" r="9" fill="#ffc83d"/>
<path d="M0 340 Q125 310 250 340 T500 340 V400 H0 Z" fill="#274f63"/><path d="M0 370 Q125 345 250 370 T500 370 V400 H0 Z" fill="#1a3a4b"/>
</svg>`;
  }
  const svgUrl = (svg) => 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
  const ASSETS = {
    a_ysolde: { key: 'ysolde', alt: 'Illustrated portrait of Ysolde Vane: a young woman with dark hair against a tide-coloured background.', file: 'ysolde.svg' },
    a_corvin: { key: 'corvin', alt: 'Illustrated portrait of Corvin Ashby, an older lamplighter.', file: 'corvin.svg' },
    a_thessaly: { key: 'thessaly', alt: 'Illustrated portrait of Lady Thessaly Brandt, the Harbour Regent.', file: 'thessaly.svg' },
    a_lantern: { key: 'lantern', alt: 'Illustration of the Lanternreach lighthouse over dark water.', file: 'lanternreach.svg', scene: true }
  };
  const assetRec = (id) => {
    const a = ASSETS[id];
    return { id, world_id: W, file_name: a.file, mime_type: 'image/svg+xml', byte_size: 2400, sha256: id, width: a.scene ? 500 : 640, height: a.scene ? 400 : 800, alt_text: a.alt, created_at: NOW };
  };

  // ---------------------------------------------------------------- chapters
  const para = (text) => ({ type: 'paragraph', content: [{ type: 'text', text }] });
  const doc = (...ps) => JSON.stringify({ type: 'doc', content: ps.map((p) => (typeof p === 'string' ? para(p) : p)) });
  const scene = { type: 'sceneBreak' };

  const CH1 = [
    'The tide went out of Port Calder an hour before dawn, and it took the harbour noise with it. Ysolde Vane stood on Saltgate Quay with a lantern in one hand and her father’s tuning fork in the other, listening to the stones.',
    'Every tidewright learned to listen first. Edric Vane had taught her that on the cold mornings when other children were still asleep: the sea had a pitch, and under the pitch there was a pattern, and under the pattern, if you were patient and a little unlucky, there was a door.',
    'Tonight the pattern was wrong. The low note that should have rolled under the quay in a slow count of nine came in sevens, and between the sevens there was a sound she had never heard from water at all. It was a bell.',
    '“You are going to fall in,” said Corvin Ashby, who had walked the whole length of the quay without her hearing him. He carried his pole and his tin of wicks, and the last unlit lamp of the Lamplighters’ Guild hung from his belt like a small, patient moon.',
    '“I am not going to fall in.” She knelt, pressed the fork to the wet stone, and let the note climb. “Corvin. Do you hear it?”',
    'He listened with his whole weathered face. For a long moment the only answer was the harbour sucking at the pilings. Then, faint and flat and unmistakably brass, the bell spoke again, three strokes, from somewhere far below the Greywater Straits.',
    'Ysolde’s mother had told her the Brass Tidebell was a story for frightened sailors. Her father had never said so. Her father, she thought, had simply stopped telling stories, a month before the sea gave him back to the quay with his coat full of sand and his fork missing.',
    'She lit the lantern, set it on the stone, and did what no apprentice was allowed to do without a master. She struck the fork against the quay and answered the bell.'
  ];
  const CHAPTERS = [
    ['1', 'The Bell Under the Quay', 3180, 'final'],
    ['2', 'Lamplight and Ledgers', 2940, 'final'],
    ['3', 'A Regent’s Invitation', 4120, 'final'],
    ['4', 'What the Straits Remember', 3560, 'revising'],
    ['5', 'Crossing to Lanternreach', 4890, 'revising'],
    ['6', 'The Keeper’s Bargain', 3720, 'revising'],
    ['7', 'Low Water', 2610, 'draft'],
    ['8', 'Sable Colours', 3340, 'draft'],
    ['9', 'The Turning Tide', 4275, 'draft'],
    ['10', 'Lanternfall', 5110, 'draft']
  ].map(([n, title, words, status], i) => ({ id: 'c' + n, position: i + 1, kind: 'chapter', number_label: n, title, word_count: words, status }));
  const chapterFull = (id) => {
    const s = CHAPTERS.find((c) => c.id === id);
    return {
      ...s, book_id: B, content: id === 'c1' ? doc(...CH1.slice(0, 4), scene, ...CH1.slice(4)) : doc(para('Draft text for ' + s.title + '.')),
      summary_text: id === 'c1' ? 'Ysolde hears the Brass Tidebell under Saltgate Quay and answers it.' : null,
      pov_entry_id: 'e_ysolde', location_entry_id: 'e_saltgate', timeline_note: id === 'c1' ? 'Night before the Emberfall tides' : null,
      notes: doc(para('Keep the bell strokes in threes.')), updated_at: NOW
    };
  };
  const worldChapters = () => CHAPTERS.map((c) => ({ id: c.id, book_id: B, book_title: BOOK.title, kind: c.kind, number_label: c.number_label, title: c.title, position: c.position }));

  const BOOK = { world_id: W, book_id: B, title: 'The Tidewright’s Daughter', subtitle: 'Book One of the Veyra Cycle', author: 'Ilsa Marrow', trim_size: '5.5x8.5' };
  const BOOK_SUMMARY = { book_id: B, world_id: W, title: BOOK.title, subtitle: BOOK.subtitle, author: BOOK.author, series_order: 1, trim_size: BOOK.trim_size, chapter_count: CHAPTERS.length, word_count: CHAPTERS.reduce((n, c) => n + c.word_count, 0), last_edited: NOW, cover_asset_id: null };

  // ---------------------------------------------------------------- entries
  // [id, type, name, subtype, summary, aliases[[text, kind]], extra]
  const ENTRY_ROWS = [
    ['e_ysolde', 'character', 'Ysolde Vane', 'Protagonist', 'A tidewright’s apprentice who hears the Brass Tidebell the night her father’s fork is finally found.', [['Sol', 'nickname'], ['the tidewright’s daughter', 'title']]],
    ['e_corvin', 'character', 'Corvin Ashby', 'Lamplighter', 'The last night-lamplighter of Saltgate Quay, keeper of Ysolde’s father’s secrets.', [['Old Ash', 'nickname']]],
    ['e_thessaly', 'character', 'Thessaly Brandt', 'Harbour Regent', 'Regent of Port Calder, who controls who may sound the tides.', [['Lady Brandt', 'title'], ['the Regent', 'title']]],
    ['e_odrin', 'character', 'Odrin Sable', 'Smuggler captain', 'Captain of the Sable Gull. Knows the Straits better than the charts do.', [['Captain Sable', 'title']]],
    ['e_marit', 'character', 'Marit Vane', 'Net-mender', 'Ysolde’s mother. Refuses to speak about the bell.', []],
    ['e_edric', 'character', 'Edric Vane', 'Tidewright (deceased)', 'Ysolde’s father, a master tidewright. Drowned at Saltgate Quay.', []],
    ['e_tobin', 'character', 'Tobin Vane', 'Ship’s boy', 'Ysolde’s younger brother.', []],
    ['e_halvard', 'character', 'Halvard Vane', 'Retired harbour pilot', 'Ysolde’s grandfather.', []],
    ['e_orsa', 'character', 'Orsa Vane', 'Chandler', 'Ysolde’s grandmother, who keeps the family’s tide tables.', []],
    ['e_portcalder', 'place', 'Port Calder', 'City', 'A walled harbour city on the mainland edge of the Greywater Straits.', []],
    ['e_saltgate', 'place', 'Saltgate Quay', 'Landmark', 'The oldest quay in Port Calder, where the tide-stones are set.', [], { parent: 'e_portcalder' }],
    ['e_lanternreach', 'place', 'Lanternreach', 'Island', 'A rocky island crowned by an unlit lighthouse.', []],
    ['e_straits', 'place', 'Greywater Straits', 'Region', 'The cold channel between Port Calder and the outer isles.', []],
    ['e_guild', 'faction', 'Lamplighters’ Guild', 'Guild', 'Keeps the harbour lamps lit and the old tide-signals honest.', [['the Guild', 'alias']]],
    ['e_regency', 'faction', 'Harbour Regency', 'Government', 'The council that governs Port Calder’s waters.', [['the Regency', 'alias']]],
    ['e_vane', 'family', 'House Vane', 'Family', 'A family of tidewrights, pilots and net-menders.', []],
    ['e_tidebell', 'item', 'Brass Tidebell', 'Artefact', 'A bell said to ring beneath the water when the tide is about to turn wrong.', [['the Tidebell', 'alias']]],
    ['e_tidewright', 'system', 'Tidewrighting', 'Magic system', 'The craft of tuning water with struck tones.', [['tidewright', 'alias'], ['tidewrights', 'alias']]]
  ];
  const ASSET_OF = { e_ysolde: 'a_ysolde', e_corvin: 'a_corvin', e_thessaly: 'a_thessaly', e_lanternreach: 'a_lantern' };
  const slugOf = (name) => name.toLowerCase().replace(/[’']/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const ENTRIES = ENTRY_ROWS.map(([id, type, name, subtype, summary, al, extra]) => ({
    id, type, name, slug: slugOf(name), subtype, summary, parent_id: extra?.parent ?? null, collision_count: 0, world_id: W,
    fields: {}, body: doc(para(summary)), notes: doc(para('')), profile_asset_id: ASSET_OF[id] ?? null, template_ref: null, updated_at: NOW,
    aliases: [
      { id: id + '_p', entry_id: id, alias: name, kind: 'primary', case_sensitive: false, ambiguous: false, collisions: [] },
      ...al.map(([a, kind], i) => ({ id: id + '_a' + i, entry_id: id, alias: a, kind, case_sensitive: false, ambiguous: false, collisions: [] }))
    ]
  }));
  const byId = Object.fromEntries(ENTRIES.map((e) => [e.id, e]));
  const E_YSOLDE = byId.e_ysolde;
  E_YSOLDE.fields = {
    role: 'Protagonist', age: '19', born: '398 AL', home: 'e_portcalder',
    appearance: 'Wiry and sea-browned, with ink on her fingers from the tide tables and a tuning fork always within reach.',
    goals: 'To learn what her father heard beneath Saltgate Quay, and to answer the bell without losing her licence.'
  };
  E_YSOLDE.body = doc(
    { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'Overview' }] },
    para('Ysolde is a second-year apprentice in the craft of [[Tidewrighting]]. She grew up on [[Saltgate Quay]] in [[Port Calder]], where her father [[Edric Vane]] taught her to hear the pattern under the tide.'),
    para('Her friendship with [[Corvin Ashby]] is the only one that survives the winter her father drowns. When she first hears the [[Brass Tidebell]] she is warned off by [[Thessaly Brandt]], which is how she knows it matters.'),
    { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'Craft' }] },
    para('She taps rather than strikes, a habit [[Marit Vane]] says she got from nowhere in particular.')
  );
  byId.e_corvin.fields = { role: 'Mentor', age: '61', home: 'e_saltgate', appearance: 'Tall, stooped, with soot at his cuffs and a lamp always unlit at his belt.', goals: 'To keep the harbour lamps lit one more winter.' };
  byId.e_thessaly.fields = { role: 'Antagonist', age: '54', home: 'e_portcalder' };
  const TEMPLATE_ID = 'builtin:character';

  const typeOf = (id) => byId[id].type;
  const link = (e) => ({ id: e.id, name: e.name, slug: e.slug, type: e.type, summary: e.summary });
  const entrySummary = (e) => ({ id: e.id, type: e.type, name: e.name, slug: e.slug, subtype: e.subtype, summary: e.summary, parent_id: e.parent_id, collision_count: 0 });

  // ---------------------------------------------------------------- relationships, membership, family
  const REL = [
    ['r1', 'e_ysolde', 'e_corvin', 'mentor', 'Apprenticed in secret to', true],
    ['r2', 'e_ysolde', 'e_thessaly', 'rival', 'Opposes', true],
    ['r3', 'e_ysolde', 'e_odrin', 'ally', 'Hires', true],
    ['r4', 'e_thessaly', 'e_odrin', 'enemy', 'Hunts', true],
    ['r5', 'e_corvin', 'e_edric', 'friend', 'Old friends', false],
    ['r6', 'e_ysolde', 'e_marit', 'family', 'Daughter of', true],
    ['r7', 'e_ysolde', 'e_tobin', 'family', 'Sister of', false],
    ['r9', 'e_thessaly', 'e_corvin', 'rival', 'Distrusts', true]
  ].map(([id, from, to, kind, label, directional]) => ({ id, world_id: W, from_entry_id: from, to_entry_id: to, kind, label, directional, description: null, start_chapter_id: null, end_chapter_id: null }));
  const MEMBERS = [
    ['m1', 'e_corvin', 'e_guild', 'Master lamplighter', 'Senior'],
    ['m2', 'e_ysolde', 'e_guild', 'Apprentice', null],
    ['m3', 'e_thessaly', 'e_regency', 'Regent', 'Head'],
    ['m4', 'e_ysolde', 'e_vane', 'Member', null],
    ['m5', 'e_marit', 'e_vane', 'Member', null]
  ].map(([id, c, g, role, rank]) => ({ id, character_id: c, group_id: g, role, rank, start_chapter_id: null, end_chapter_id: null, notes: null }));
  const entryRels = (entryId) => REL.filter((r) => r.from_entry_id === entryId || r.to_entry_id === entryId).map((r) => {
    const outgoing = r.from_entry_id === entryId;
    const other = byId[outgoing ? r.to_entry_id : r.from_entry_id];
    return { ...r, other_entry_id: other.id, other_name: other.name, other_type: other.type, outgoing };
  });
  const graph = () => {
    const deg = {};
    const edges = [
      ...REL.map((r) => ({ id: r.id, source: 'relationship', from: r.from_entry_id, to: r.to_entry_id, kind: r.kind, label: r.label, directional: r.directional, start_chapter_id: null, end_chapter_id: null })),
      ...MEMBERS.map((m) => ({ id: m.id, source: 'membership', from: m.character_id, to: m.group_id, kind: 'member', label: m.role, directional: true, start_chapter_id: null, end_chapter_id: null }))
    ];
    edges.forEach((e) => { deg[e.from] = (deg[e.from] || 0) + 1; deg[e.to] = (deg[e.to] || 0) + 1; });
    const nodes = Object.keys(deg).map((id) => ({ id, name: byId[id].name, type: byId[id].type, degree: deg[id] }));
    return { nodes, edges };
  };

  const FAMILY_LINKS = [
    ['f1', 'e_halvard', 'e_edric', 'biological', 1], ['f2', 'e_orsa', 'e_edric', 'biological', 1],
    ['f3', 'e_edric', 'e_ysolde', 'biological', 1], ['f4', 'e_marit', 'e_ysolde', 'biological', 1],
    ['f5', 'e_edric', 'e_tobin', 'biological', 2], ['f6', 'e_marit', 'e_tobin', 'biological', 2]
  ].map(([id, p, c, kind, order]) => ({ id, parent_id: p, child_id: c, kind, child_order: order, start_chapter_id: null, end_chapter_id: null, notes: null }));
  const PARTNERSHIPS = [
    { id: 'p1', entry_a_id: 'e_halvard', entry_b_id: 'e_orsa', kind: 'marriage', start_chapter_id: null, end_chapter_id: null, end_reason: null, notes: null },
    { id: 'p2', entry_a_id: 'e_edric', entry_b_id: 'e_marit', kind: 'marriage', start_chapter_id: null, end_chapter_id: null, end_reason: 'death', notes: null }
  ];
  const BORN = { e_halvard: ['288 AL', '371 AL'], e_orsa: ['291 AL', null], e_edric: ['361 AL', '417 AL'], e_marit: ['365 AL', null], e_ysolde: ['398 AL', null], e_tobin: ['404 AL', null] };
  const SIBLING_LINKS = [];
  const familyGraph = (focus) => ({
    focus_id: focus,
    nodes: Object.keys(BORN).map((id) => ({ id, name: byId[id].name, slug: byId[id].slug, profile_asset_id: ASSET_OF[id] ?? null, born: BORN[id][0], died: BORN[id][1] })),
    links: FAMILY_LINKS, partnerships: PARTNERSHIPS, sibling_links: SIBLING_LINKS
  });

  // ---------------------------------------------------------------- appearances / mentions
  const MENTION = {
    e_ysolde: ['c1', 'c2', 'c3', 'c4', 'c5'], e_corvin: ['c1', 'c2', 'c6'], e_thessaly: ['c3', 'c8'], e_saltgate: ['c1', 'c2'], e_tidebell: ['c1', 'c4', 'c9'],
    e_odrin: ['c8'], e_portcalder: ['c1', 'c3']
  };
  const appearance = (entryId, cid, count) => {
    const c = CHAPTERS.find((x) => x.id === cid);
    return { chapter_id: cid, book_id: B, book_title: BOOK.title, kind: 'chapter', number_label: c.number_label, title: c.title, position: c.position, mention_count: count };
  };
  const appearances = (entryId) => (MENTION[entryId] || []).map((cid, i) => appearance(entryId, cid, 9 - i));

  // ---------------------------------------------------------------- timeline
  const MONTHS = ['Frostwane', 'Tidecall', 'Greenrise', 'Highsun', 'Emberfall', 'Duskmere'].map((name) => ({ name, days: 40 }));
  const DPY = 240;
  const CAL = {
    id: 'cal1', world_id: W, name: 'Veyran Reckoning', months: MONTHS, weekdays: ['Lampday', 'Tideday', 'Saltday', 'Bellday', 'Windday'],
    eras: [{ id: 'era_al', name: 'Age of Lanterns', direction: 'up', offset: 0 }, { id: 'era_bl', name: 'Before the Lanterns', direction: 'down', offset: 0 }],
    is_default: true, created_at: NOW, updated_at: NOW
  };
  // end: a year (imprecise, drawn hatched) or [year, month, day] (a span of days).
  const ev = (id, title, y, m, d, parts, chapter, entry, summary, end) => {
    const day = y * DPY + (m - 1) * 40 + (d == null ? 0 : d - 1);
    const spanDays = Array.isArray(end);
    const endYear = spanDays ? end[0] : end;
    const toDay = spanDays ? end[0] * DPY + (end[1] - 1) * 40 + end[2] : end != null ? (end + 1) * DPY : day + 1;
    return {
      id, world_id: W, calendar_id: "cal1", title, summary: summary ?? null,
      start: { era: "era_al", year: y, month: d == null ? null : m, day: d },
      end: end == null ? null : spanDays ? { era: "era_al", year: end[0], month: end[1], day: end[2] } : { era: "era_al", year: end, month: null, day: null },
      label: spanDays ? d + " " + MONTHS[m - 1].name + " " + y + " AL to " + end[2] + " " + MONTHS[end[1] - 1].name + " " + end[0] + " AL" : end != null ? y + "\u2013" + endYear + " AL" : d + " " + MONTHS[m - 1].name + " " + y + " AL",
      group: y + " AL",
      from_day: day, to_day: toDay, uncertain: end != null && !spanDays,
      entry: entry ? { id: entry, name: byId[entry].name, type: byId[entry].type } : null, chapter_id: chapter ?? null,
      participants: parts.map((p) => ({ id: p, name: byId[p].name, type: byId[p].type })), updated_at: NOW
    };
  };
  const EVENTS = [
    ev("t1", "Ysolde is born", 398, 5, 9, ["e_ysolde", "e_marit"], null, null),
    ev("t2", "The Long Quiet", 405, 1, null, ["e_regency"], null, null, "Years when no tide was sounded in Port Calder.", 410),
    ev("t3", "Edric hears the Tidebell", 415, 6, 14, ["e_edric", "e_tidebell"], null, "e_tidebell", "He tells no one but Corvin."),
    ev("t4", "Edric drowns at Saltgate Quay", 416, 1, 9, ["e_edric", "e_corvin"], null, "e_saltgate"),
    ev("t5", "Ysolde answers the bell", 416, 2, 12, ["e_ysolde", "e_corvin"], "c1", "e_tidebell", "The opening of the book."),
    ev("t6", "The Regent\u2019s invitation", 416, 3, 3, ["e_ysolde", "e_thessaly"], "c3", null),
    ev("t7", "Crossing to Lanternreach", 416, 4, 22, ["e_ysolde", "e_odrin"], "c5", "e_lanternreach", "Three weeks on the Sable Gull.", [416, 5, 12]),
    ev("t10", "The season of low water", 416, 5, 20, ["e_ysolde"], "c7", null, "No tide worth the name for forty days.", [416, 6, 38]),
    ev("t8", "The Sable Colours raised", 416, 6, 5, ["e_odrin", "e_thessaly"], "c8", null),
    ev("t9", "Lanternfall", 417, 1, 10, ["e_ysolde", "e_corvin", "e_thessaly"], "c10", "e_lanternreach")
  ];

  // ---------------------------------------------------------------- story lens
  const FACTS = [
    ['k1', 'The Brass Tidebell rings only for a tidewright who is about to die.', 'e_tidebell', true, 'c1', 'c4'],
    ['k2', 'Edric Vane did not drown by accident.', 'e_edric', true, 'c1', 'c9'],
    ['k3', 'Thessaly Brandt has sold tide licences to smugglers.', 'e_thessaly', true, 'c2', 'c8'],
    ['k4', 'The lighthouse on Lanternreach has never been lit by a lamplighter.', 'e_lanternreach', false, 'c1', 'c6'],
    ['k5', 'Odrin Sable carries Edric’s missing tuning fork.', 'e_odrin', true, 'c3', 'c5']
  ].map(([id, text, about, isTrue, from, reveal]) => ({ id, world_id: W, about_entry_id: about, about_entry_name: byId[about].name, text, is_true: isTrue, from_chapter_id: from, reveal_chapter_id: reveal, knower_count: 0, created_at: NOW, updated_at: NOW }));
  const KNOW = [
    // [id, fact, entry, learned, stance, how]
    ['n1', 'k1', 'e_corvin', 'c1', 'knows', 'Heard it from Edric years ago'],
    ['n2', 'k1', 'e_thessaly', 'c1', 'knows', 'Guild records'],
    ['n3', 'k1', 'e_ysolde', 'c4', 'knows', 'Corvin tells her at the lamp-house'],
    ['n4', 'k2', 'e_corvin', 'c2', 'suspects', 'The wrong tide-count the night he died'],
    ['n5', 'k2', 'e_thessaly', 'c1', 'knows', null],
    ['n6', 'k2', 'e_ysolde', 'c9', 'knows', 'Reads the Regent’s ledger'],
    ['n7', 'k3', 'e_odrin', 'c2', 'knows', 'He bought them'],
    ['n8', 'k3', 'e_ysolde', 'c6', 'suspects', 'Odrin lets it slip'],
    ['n9', 'k3', 'e_corvin', 'c6', 'believes', null],
    ['n10', 'k4', 'e_ysolde', 'c3', 'believes', 'The harbour rumour'],
    ['n11', 'k4', 'e_tobin', 'c3', 'believes', null],
    ['n12', 'k5', 'e_odrin', 'c3', 'knows', null]
  ].map(([id, fact, entry, ch, stance, how]) => ({ id, fact_id: fact, entry_id: entry, entry_name: byId[entry].name, learned_chapter_id: ch, learned_cleared: false, stance, how, notes: null, created_at: NOW, updated_at: NOW }));
  const rank = (cid) => CHAPTERS.findIndex((c) => c.id === cid);
  const asOfRank = (asOf) => (asOf ? rank(asOf) : CHAPTERS.length - 1);
  const factWith = (f) => ({ ...f, knower_count: KNOW.filter((k) => k.fact_id === f.id).length });
  const readerKnows = (f, n) => f.reveal_chapter_id == null || rank(f.reveal_chapter_id) <= n;
  const latest = (list, n) => { const ok = list.filter((k) => k.learned_chapter_id == null || rank(k.learned_chapter_id) <= n); return ok.length ? ok[ok.length - 1] : null; };

  // ---------------------------------------------------------------- boards
  const bi = (id, kind, x, y, w, h, extra = {}) => ({
    id, board_id: 'bd1', kind, x, y, width: w, height: h, z: Object.keys(BOARD_ITEMS).length, text: null, color: null,
    entry_id: null, entry_name: null, entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...extra
  });
  const BOARD_ITEMS = {};
  const addItem = (it) => { BOARD_ITEMS[it.id] = it; };
  const entryItem = (id, entryId, x, y) => { const e = byId[entryId]; addItem(bi(id, 'entry', x, y, 220, 110, { entry_id: e.id, entry_name: e.name, entry_type: e.type, entry_slug: e.slug, entry_summary: e.summary })); };
  entryItem('i1', 'e_ysolde', 40, 200); entryItem('i2', 'e_tidebell', 380, 40); entryItem('i3', 'e_corvin', 380, 360); entryItem('i4', 'e_thessaly', 760, 200);
  addItem(bi('i5', 'note', 380, 210, 190, 110, { text: 'Who rang it before Edric?', color: 'yellow' }));
  addItem(bi('i6', 'note', 760, 40, 200, 120, { text: 'The Regent needs the bell silent before Emberfall.', color: 'pink' }));
  addItem(bi('i7', 'note', 40, 380, 200, 110, { text: 'Chapter 4: Corvin tells her about the pattern.', color: 'green' }));
  addItem(bi('i8', 'image', 760, 380, 260, 208, { asset_id: 'a_lantern', asset_alt: ASSETS.a_lantern.alt, asset_width: 500, asset_height: 400 }));
  addItem(bi('i9', 'note', 1080, 210, 180, 100, { text: 'Lanternfall: everyone is in the same place.', color: 'blue' }));
  const BOARD_LINKS = [
    ['l1', 'i1', 'i2', 'hears', 'forward'], ['l2', 'i1', 'i3', 'trusts', 'both'], ['l3', 'i4', 'i2', 'wants silenced', 'forward'],
    ['l4', 'i3', 'i2', 'knows the story', 'forward'], ['l5', 'i4', 'i9', null, 'none']
  ].map(([id, from, to, label, direction]) => ({ id, board_id: 'bd1', from_item_id: from, to_item_id: to, label, direction }));
  const boardRecord = { id: 'bd1', world_id: W, name: 'Who rang the bell?', view_cx: 520, view_cy: 290, view_zoom: 0.9, created_at: NOW, updated_at: NOW };

  // ---------------------------------------------------------------- settings (the capture script may change these)
  const SETTINGS = { theme: 'light', nav_collapsed: 'false', tab_indent: 'true', spellcheck: 'true' };
  if (window.__wfSettings) Object.assign(SETTINGS, window.__wfSettings);

  // ---------------------------------------------------------------- command table
  const emptyTheme = { themes: [], warnings: [], dir: '~/Library/Application Support/InkAlly/themes' };
  // Saved graph positions (graph units, 900 x 600). Using the app's own "pinned position" data keeps the capture
  // deterministic and the labels readable; the force simulation is not involved for pinned nodes.
  const GRAPH_PINS = { e_ysolde: [450, 310], e_corvin: [250, 150], e_edric: [80, 60], e_guild: [110, 270], e_thessaly: [690, 160], e_regency: [830, 70], e_odrin: [640, 440], e_marit: [300, 500], e_tobin: [500, 550], e_vane: [120, 440] };
  const layoutStore = { graph: Object.entries(GRAPH_PINS).map(([node_key, [x, y]]) => ({ node_key, x, y })) };
  const H = {
    get_book: () => BOOK,
    list_books_cmd: () => [BOOK_SUMMARY],
    set_active_book_cmd: () => BOOK,
    get_book_style_cmd: () => ({}),
    update_book_style_cmd: (a) => a.patch,
    list_chapters_cmd: () => CHAPTERS,
    list_chapter_overview_cmd: () => CHAPTERS.map((c) => { const f = chapterFull(c.id); return { ...c, summary_text: f.summary_text, pov_entry_id: f.pov_entry_id }; }),
    get_chapter_cmd: (a) => chapterFull(a.id),
    save_chapter_content_cmd: () => ({ word_count: 3180, updated_at: NOW, revision_created: false }),
    update_chapter_breakdown_cmd: () => chapterFull('c1'),
    list_revisions_cmd: () => [],
    list_world_chapters_cmd: () => worldChapters(),
    list_settings_cmd: () => SETTINGS,
    get_setting_cmd: (a) => SETTINGS[a.key] ?? null,
    set_setting_cmd: (a) => { SETTINGS[a.key] = a.value; return null; },
    spell_check_cmd: () => ({ supported: true, misspelled: [] }),
    spell_suggest_cmd: () => [],
    list_themes_cmd: () => emptyTheme,
    list_world_aliases_cmd: () => ENTRIES.flatMap((e) => e.aliases.map((a) => ({ entry_id: e.id, name: e.name, type: e.type, alias: a.alias, case_sensitive: false, ambiguous: false }))),
    list_glossary_cmd: () => [],
    chapter_characters_cmd: () => ['e_ysolde', 'e_corvin'].map((id) => ({ entry_id: id, name: byId[id].name, type: 'character', slug: byId[id].slug, mention_count: 7, first_offset: 12 })),
    chapter_ambiguous_cmd: () => [],
    ambiguous_review_list_cmd: () => [],
    list_entries_cmd: (a) => ENTRIES.filter((e) => !a.entryType || e.type === a.entryType).map(entrySummary),
    get_entry_cmd: (a) => byId[a.id],
    list_templates_cmd: () => [],
    entry_appearances_cmd: (a) => appearances(a.entryId),
    first_appearance_cmd: (a) => appearances(a.entryId)[0] ?? null,
    entry_links_cmd: (a) => {
      const body = byId[a.entryId].body;
      const out = []; const seen = new Set();
      for (const m of body.matchAll(/\[\[([^\]]+)\]\]/g)) {
        if (seen.has(m[1])) continue; seen.add(m[1]);
        const t = ENTRIES.find((e) => e.name === m[1]);
        out.push({ target_text: m[1], target: t ? link(t) : null });
      }
      return out;
    },
    entry_backlinks_cmd: (a) => ENTRIES.filter((e) => e.id !== a.entryId && e.body.includes('[[' + byId[a.entryId].name + ']]')).map((e) => ({ source_id: e.id, source_name: e.name, source_slug: e.slug, source_type: e.type, source_summary: e.summary, texts: [byId[a.entryId].name] })),
    entry_tags_cmd: (a) => (a.entryId === 'e_ysolde' ? [{ id: 't_pov', name: 'point of view', count: 1 }, { id: 't_tw', name: 'tidewright', count: 3 }] : []),
    list_tags_cmd: () => [],
    resolve_slug_cmd: (a) => { const e = ENTRIES.find((x) => x.slug === a.slug); return e ? { entry_id: e.id, slug: e.slug, redirected: false } : null; },
    entry_reveal_point_cmd: () => null,
    list_entry_book_states_cmd: () => [],
    list_entry_relationships_cmd: (a) => entryRels(a.entryId),
    list_world_relationships_cmd: () => REL,
    relationship_kinds_cmd: () => [],
    list_character_memberships_cmd: (a) => MEMBERS.filter((m) => m.character_id === a.characterId).map((m) => ({ ...m, group_name: byId[m.group_id].name, group_type: byId[m.group_id].type })),
    list_group_members_cmd: (a) => MEMBERS.filter((m) => m.group_id === a.groupId).map((m) => ({ ...m, member_name: byId[m.character_id].name })),
    character_relatives_cmd: (a) => (a.entryId === 'e_ysolde'
      ? { parents: [{ id: 'e_edric', name: 'Edric Vane', slug: 'edric-vane', kind: 'biological', link_id: 'f3' }, { id: 'e_marit', name: 'Marit Vane', slug: 'marit-vane', kind: 'biological', link_id: 'f4' }], partners: [], children: [], siblings: [{ id: 'e_tobin', name: 'Tobin Vane', slug: 'tobin-vane' }], half_siblings: [], step_siblings: [], grandparents: [{ id: 'e_halvard', name: 'Halvard Vane', slug: 'halvard-vane' }, { id: 'e_orsa', name: 'Orsa Vane', slug: 'orsa-vane' }], aunts_uncles: [], cousins: [], in_laws: [] }
      : { parents: [], partners: [], children: [], siblings: [], half_siblings: [], step_siblings: [], grandparents: [], aunts_uncles: [], cousins: [], in_laws: [] }),
    place_breadcrumb_cmd: (a) => { const e = byId[a.entryId]; const out = []; let c = e; while (c) { out.unshift({ id: c.id, name: c.name, slug: c.slug, subtype: c.subtype }); c = c.parent_id ? byId[c.parent_id] : null; } return out; },
    place_children_cmd: () => [],
    place_connections_cmd: () => ({ residents: [], rulers: [], based_here: [] }),
    maps_for_entry_cmd: () => ({ maps: [], items: [] }),
    boards_for_entry_cmd: () => [],
    list_entry_knowledge_cmd: () => [],
    get_life_dates_cmd: () => ({ born: null, died: null }),
    get_asset_cmd: (a) => assetRec(a.id),
    asset_data_url_cmd: (a) => svgUrl(ASSETS[a.id].scene ? lanternSvg() : portraitSvg(ASSETS[a.id].key)),
    images_missing_alt_cmd: () => [],

    get_graph_cmd: () => graph(),
    list_view_layout_cmd: (a) => layoutStore[a.view] || [],
    save_view_layout_cmd: (a) => { layoutStore[a.view] = a.positions; return null; },
    reset_view_layout_cmd: () => null,
    get_family_graph_cmd: (a) => familyGraph(a.entryId),
    list_entry_family_links_cmd: (a) => FAMILY_LINKS.filter((l) => l.parent_id === a.entryId || l.child_id === a.entryId).map((l) => {
      const isParent = l.parent_id === a.entryId; const other = byId[isParent ? l.child_id : l.parent_id];
      return { ...l, other_entry_id: other.id, other_name: other.name, entry_is_parent: isParent };
    }),
    create_sibling_link_cmd: (a) => { const l = { id: 'sb' + (SIBLING_LINKS.length + 1), entry_a_id: a.input.entry_a_id, entry_b_id: a.input.entry_b_id, kind: a.input.kind ?? 'full', notes: a.input.notes ?? null }; SIBLING_LINKS.push(l); return l; },
    update_sibling_link_cmd: (a) => { const l = SIBLING_LINKS.find((x) => x.id === a.id); Object.assign(l, a.update); return l; },
    delete_sibling_link_cmd: (a) => { const i = SIBLING_LINKS.findIndex((x) => x.id === a.id); if (i >= 0) SIBLING_LINKS.splice(i, 1); return null; },
    list_entry_sibling_links_cmd: (a) => SIBLING_LINKS.filter((l) => l.entry_a_id === a.entryId || l.entry_b_id === a.entryId).map((l) => {
      const other = byId[l.entry_a_id === a.entryId ? l.entry_b_id : l.entry_a_id];
      return { ...l, other_entry_id: other.id, other_name: other.name };
    }),
    suggest_entry_siblings_cmd: () => [],
    list_entry_partnerships_cmd: (a) => PARTNERSHIPS.filter((p) => p.entry_a_id === a.entryId || p.entry_b_id === a.entryId).map((p) => {
      const other = byId[p.entry_a_id === a.entryId ? p.entry_b_id : p.entry_a_id];
      return { ...p, other_entry_id: other.id, other_name: other.name };
    }),

    list_calendars_cmd: () => [CAL],
    list_timeline_cmd: (a) => [...EVENTS].sort((x, y) => x.from_day - y.from_day).filter((e) => !a.entryId || e.participants.some((p) => p.id === a.entryId) || e.entry?.id === a.entryId),

    list_boards_cmd: () => [{ id: 'bd1', name: boardRecord.name, item_count: Object.keys(BOARD_ITEMS).length, link_count: BOARD_LINKS.length, updated_at: NOW }],
    get_board_cmd: () => ({ board: boardRecord, items: Object.values(BOARD_ITEMS), links: BOARD_LINKS }),
    update_board_cmd: () => boardRecord,
    move_board_items_cmd: () => null,

    list_facts_cmd: () => FACTS.map(factWith),
    character_knowledge_cmd: (a) => {
      const n = asOfRank(a.asOfChapterId);
      return FACTS.map((f) => {
        const recs = KNOW.filter((k) => k.fact_id === f.id && k.entry_id === a.entryId);
        const rec = latest(recs, n);
        return rec ? { record: rec, fact: factWith(f), reader_knows: readerKnows(f, n) } : null;
      }).filter(Boolean);
    },
    fact_knowers_cmd: (a) => {
      const n = asOfRank(a.asOfChapterId); const f = FACTS.find((x) => x.id === a.factId);
      const per = {};
      KNOW.filter((k) => k.fact_id === f.id && (k.learned_chapter_id == null || rank(k.learned_chapter_id) <= n)).forEach((k) => { per[k.entry_id] = k; });
      return { fact: factWith(f), reader_knows: readerKnows(f, n), knowers: Object.values(per) };
    },
    irony_gaps_cmd: (a) => {
      const n = asOfRank(a.asOfChapterId);
      return FACTS.filter((f) => rank(f.from_chapter_id) <= n && readerKnows(f, n)).map((f) => {
        const rec = latest(KNOW.filter((k) => k.fact_id === f.id && k.entry_id === a.entryId), n);
        return rec && rec.stance === 'knows' ? null : { fact: factWith(f), stance: rec ? rec.stance : null, learned_chapter_id: rec ? rec.learned_chapter_id : null };
      }).filter(Boolean);
    },

    // The Rust exporter cannot run in a browser, so epub_preview_cmd is the one answer here that is written by hand
    // rather than produced by the app's backend. It follows epub.rs for the default book style: the same element and
    // class names (section.chapter, p.break, section.titlepage...) and the stylesheet rules those pages use, copied
    // from stylesheet() with its values worked out (1.5em indent, 6.154em chapter drop). Only the rules this
    // preview needs are included. The real e-reader component (iframe, text size, themes, paging) renders it.
    get_book_layout_cmd: () => ({ saved: false, settings: { trim: { preset: 'trade', width_mm: 152, height_mm: 229 }, margins: { inner_mm: 20, outer_mm: 15, top_mm: 20, bottom_mm: 20 }, body: { font_family: 'Georgia', font_size_pt: 11, line_height: 1.4, paragraph_style: 'indent' }, scene_break_glyph: '* * *', chapter: { number_format: 'number', show_title: true, new_page: true, drop_mm: 20 }, matter: { title_page: true, copyright: { include: false, text: '' }, dedication: { include: false, text: '' }, epigraph: { include: false, text: '' }, acknowledgements: { include: false, text: '' }, about_author: { include: false, text: '' } } } }),
    epub_preview_cmd: () => {
      const css = [
        "body { font-family: Georgia, 'Times New Roman', serif; line-height: 1.4; margin: 0 5%; }",
        'p { margin: 0 0 0em; text-indent: 1.5em; }',
        'h1 + p, h2 + p, h3 + p, p.break + p, blockquote > p:first-child { text-indent: 0; }',
        // 20 mm chapter drop at 11 pt: 20 * 2.8346 / 11 + 1 = 6.154em (see stylesheet() in src-tauri/src/export/epub.rs)
        'h1 { font-size: 1.6em; line-height: 1.2; text-align: center; margin: 6.154em 0 1.5em; page-break-after: avoid; break-after: avoid; }',
        'h2 { font-size: 1.3em; line-height: 1.2; margin: 1.5em 0 0.8em; page-break-after: avoid; break-after: avoid; }',
        'h3 { font-size: 1.1em; line-height: 1.2; margin: 1.2em 0 0.6em; page-break-after: avoid; break-after: avoid; }',
        'p.break { text-align: center; text-indent: 0; margin: 1.2em 0; }',
        'img { max-width: 100%; height: auto; }',
        'section.titlepage { text-align: center; margin-top: 25%; }',
        'h1.book-title { font-size: 2.2em; margin: 0 0 0.5em; }',
        'p.book-subtitle { font-size: 1.2em; font-style: italic; text-indent: 0; margin-bottom: 2em; }',
        'p.book-author { font-size: 1.3em; text-indent: 0; }'
      ].join('\n');
      const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
      const ps = (list) => list.map((t) => `<p>${esc(t)}</p>`).join('');
      const chapter1 = `<section class="chapter"><h1>Chapter 1. The Bell Under the Quay</h1>${ps(CH1.slice(0, 4))}<p class="break">* * *</p>${ps(CH1.slice(4))}</section>`;
      const chapter2 = `<section class="chapter"><h1>Chapter 2. Lamplight and Ledgers</h1>${ps(['The Guild kept its ledgers in a room above the harbour clock, and the ledgers did not lie. Ysolde had been told that so often she had begun to suspect it.'])}</section>`;
      return {
        css,
        pages: [
          { id: 'title001', kind: 'title', title: 'Title Page', html: `<section class="titlepage"><h1 class="book-title">${esc(BOOK.title)}</h1><p class="book-subtitle">${esc(BOOK.subtitle)}</p><p class="book-author">${esc(BOOK.author)}</p></section>` },
          { id: 'chapter002', kind: 'chapter', title: 'Chapter 1. The Bell Under the Quay', html: chapter1 },
          { id: 'chapter003', kind: 'chapter', title: 'Chapter 2. Lamplight and Ledgers', html: chapter2 }
        ]
      };
    },

    'plugin:dialog|open': () => null,
    'plugin:dialog|save': () => null
  };

  window.__wfHandlers = H;
  window.__wfFixtures = { ENTRIES, CHAPTERS, EVENTS, FACTS, KNOW, BOARD_ITEMS, BOARD_LINKS, CAL, ASSETS, portraitSvg, lanternSvg, set: (name, fn) => { H[name] = fn; } };
  window.__wfMissing = [];

  let cb = 0;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    convertFileSrc: (p) => p,
    transformCallback: () => ++cb,
    unregisterCallback: () => {},
    invoke: async (cmd, args) => {
      const h = H[cmd];
      if (!h) {
        if (!window.__wfMissing.includes(cmd)) window.__wfMissing.push(cmd);
        return /^(list_|.*_list)/.test(cmd) ? [] : null;
      }
      return clone(h(args || {}));
    }
  };
})();
