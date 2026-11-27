<script lang="ts">
  /**
   * A live, inert mock of the app drawn with the given variables. The variables are set on this container only
   * (inline style), so the real app keeps its own theme. Callers pass complete, validated values; anything
   * outside the known list or failing the loader's value check is dropped here as well. Pure.
   */
  import { VARIABLE_NAMES } from '$lib/themes';
  import { checkValue } from '$lib/themes/validate';

  let { variables }: { variables: Record<string, string> } = $props();
  const style = $derived(
    VARIABLE_NAMES.filter((n) => variables[n] !== undefined && checkValue(variables[n].trim()) === null)
      .map((n) => `${n}:${variables[n].trim()}`).join(';')
  );
</script>

<div class="pv" {style} data-testid="theme-preview" role="group" aria-label="Live preview of the theme" inert>
  <aside class="side">
    <div class="book">The Ember Crown</div>
    <div class="nv">Home</div><div class="nv on">Write</div><div class="nv">Read</div>
    <h6>World</h6>
    <div class="nv">Entries</div><div class="nv">Timeline</div><div class="nv">Story lens</div>
  </aside>
  <div class="main">
    <div class="top">
      <span class="title">Chapter 7 · The Emberglass</span>
      <button type="button" class="pb">Export</button>
      <button type="button" class="pb pri">Save chapter</button>
    </div>
    <div class="body">
      <div class="ed">
        <h3>The Emberglass</h3>
        <p>Ilsa did not look up. <span class="m g">The Salt Guild</span> had a way of arriving first, and the cold smelled of <span class="m p">Varrow Pass</span>.</p>
        <p>“You <span class="sq">recieved</span> the letter,” said <span class="m c">Corvin</span>, setting the <span class="m t">Emberglass</span> down. <span class="m a">Mara</span> would have known.</p>
        <p class="muted">1,412 words · draft 2</p>
      </div>
      <div class="card">
        <div class="ty">Thing</div>
        <h4>The Emberglass</h4>
        <p>A palm-sized lens that warms toward lies. Last seen in Varrow Pass.</p>
        <div class="tags"><span>artefact</span><span>spoiler: ch. 9</span></div>
      </div>
    </div>
  </div>
</div>

<style>
  .pv { display: flex; min-height: 22rem; background: var(--bg); color: var(--fg); font-family: var(--font-ui); border: 1px solid var(--divider); border-radius: 6px; overflow: hidden; font-size: 0.85rem; }
  .side { width: 9rem; flex: none; background: var(--surface); border-right: 1px solid var(--divider); padding: 0.6rem 0.4rem; display: flex; flex-direction: column; gap: 0.1rem; }
  .book { font-weight: 600; padding: 0 0.4rem 0.5rem; }
  .nv { padding: 0.25rem 0.5rem; border-radius: 4px; }
  .nv.on { background: var(--accent-soft); color: var(--fg); }
  .side h6 { margin: 0.6rem 0 0.1rem 0.5rem; font-size: 0.68rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .top { display: flex; align-items: center; gap: 0.4rem; padding: 0.4rem 0.7rem; border-bottom: 1px solid var(--divider); }
  .title { flex: 1; color: var(--muted); }
  .pb { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: 4px; padding: 0.2rem 0.6rem; }
  .pb.pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .body { display: grid; grid-template-columns: minmax(0, 1fr) 11rem; gap: 0.8rem; padding: 0.8rem; }
  .ed { font-family: var(--font-prose); line-height: 1.55; }
  .ed h3 { margin: 0 0 0.4rem; }
  .ed p { margin: 0 0 0.5rem; }
  .muted { color: var(--muted); font-family: var(--font-ui); font-size: 0.78rem; }
  .m { border-bottom: 2px solid currentColor; }
  .m.c { color: var(--m-character); } .m.p { color: var(--m-place); } .m.g { color: var(--m-group); }
  .m.t { color: var(--m-thing); } .m.a { color: var(--m-ambiguous); }
  .sq { text-decoration: underline wavy var(--spell); }
  .card { align-self: start; background: var(--surface); border: 1px solid var(--divider); border-radius: 6px; padding: 0.6rem; }
  .card h4 { margin: 0.1rem 0 0.3rem; }
  .card p { margin: 0 0 0.4rem; color: var(--muted); }
  .ty { color: var(--m-thing); font-size: 0.72rem; text-transform: uppercase; letter-spacing: 0.05em; }
  .tags { display: flex; gap: 0.3rem; flex-wrap: wrap; }
  .tags span { background: var(--hover); border-radius: 999px; padding: 0 0.5rem; font-size: 0.72rem; }
  @media (max-width: 800px) { .body { grid-template-columns: 1fr; } }
</style>
