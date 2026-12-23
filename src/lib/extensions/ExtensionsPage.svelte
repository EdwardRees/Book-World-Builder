<script lang="ts">
  /**
   * Where a person manages the extensions on this computer: install from a file, approve what each may do, switch on and
   * off, change its settings, remove. Desktop only; the route imports this only when `__WF_DESKTOP__ && inTauri`.
   */
  import { untrack } from 'svelte';
  import { extensionsApi } from './api';
  import { settings } from '$lib/stores/settings.svelte';
  import SettingsForm from './SettingsForm.svelte';
  import { approvalFromGrants, approveAll, describeGrant, describePermission, grantsFor, needsWorlds, toExtError, toggle, type Approval } from './view';
  import type { ExtensionInfo, ExtensionsApi, StagePreview } from './types';

  let { api = extensionsApi }: { api?: ExtensionsApi } = $props();

  let list = $state<ExtensionInfo[] | null>(null);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let staged = $state<StagePreview | null>(null);
  let approval = $state<Approval>({ accepted: new Set(), worlds: [] });
  let worlds = $state<{ id: string; name: string }[]>([]);
  let enableOnInstall = $state(true);
  let busy = $state(false);
  let openSettings = $state<string | null>(null);
  /** The extension whose permissions are being edited, and the choices so far. */
  let editing = $state<ExtensionInfo | null>(null);
  let editApproval = $state<Approval>({ accepted: new Set(), worlds: [] });
  let removing = $state<ExtensionInfo | null>(null);
  let keepData = $state(false);

  const worldName = (id: string) => worlds.find((w) => w.id === id)?.name ?? 'a book that is no longer here';
  const stagedNeedsWorlds = $derived(staged ? needsWorlds(staged.manifest.permissions, approval) : false);

  async function refresh() {
    try {
      list = await api.list();
    } catch (e) {
      error = toExtError(e).message;
    }
  }

  // Nothing is read until extensions are switched on, and everything is read when they are.
  $effect(() => {
    if (!settings.extensions) return;
    untrack(() => {
      void refresh();
      void api.worlds().then((w) => (worlds = w)).catch(() => {});
    });
  });

  async function pick(dev = false) {
    error = notice = null;
    const path = await (dev ? api.pickFolder() : api.pickFile());
    if (!path) return;
    busy = true;
    try {
      staged = await (dev ? api.stageDir(path) : api.stage(path));
      approval = approveAll(staged.manifest.permissions);
      enableOnInstall = true;
    } catch (e) {
      error = toExtError(e).message;
    } finally {
      busy = false;
    }
  }

  async function cancelInstall() {
    const s = staged;
    staged = null;
    if (s) await api.cancel(s.token).catch(() => {});
  }

  async function confirmInstall() {
    if (!staged || stagedNeedsWorlds || busy) return;
    busy = true;
    try {
      const r = await api.confirm(staged.token, grantsFor(staged.manifest.permissions, approval), enableOnInstall);
      notice = `${r.info.name} ${r.info.version} is installed${r.info.enabled ? '' : ' and switched off'}.` + (r.reset_settings.length ? ` These settings went back to their defaults: ${r.reset_settings.join(', ')}.` : '');
      staged = null;
      await refresh();
    } catch (e) {
      error = toExtError(e).message;
    } finally {
      busy = false;
    }
  }

  async function setEnabled(x: ExtensionInfo, on: boolean) {
    error = null;
    try {
      const u = await api.setEnabled(x.id, on);
      list = list!.map((y) => (y.id === u.id ? u : y));
    } catch (e) {
      error = toExtError(e).message;
      await refresh();
    }
  }

  function startEdit(x: ExtensionInfo) {
    editing = x;
    editApproval = approvalFromGrants(x.grants);
  }

  const editNeedsWorlds = $derived(editing ? needsWorlds(editing.manifest.permissions, editApproval) : false);

  async function saveEdit() {
    const x = editing;
    if (!x || editNeedsWorlds || busy) return;
    busy = true;
    try {
      const u = await api.setGrants(x.id, grantsFor(x.manifest.permissions, editApproval));
      list = list!.map((y) => (y.id === u.id ? u : y));
      editing = null;
      notice = `Permissions for ${x.name} were saved.`;
    } catch (e) {
      error = toExtError(e).message;
    } finally {
      busy = false;
    }
  }

  async function confirmRemove() {
    const x = removing;
    if (!x) return;
    removing = null;
    try {
      await api.remove(x.id, keepData);
      notice = `${x.name} was removed${keepData ? ', and its saved data was kept' : ''}.`;
      await refresh();
    } catch (e) {
      error = toExtError(e).message;
    }
    keepData = false;
  }
</script>

<main>
  <h1>Extensions</h1>
  {#if !settings.extensions}
    <section class="prompt" aria-labelledby="off-h">
      <h2 id="off-h">Extensions are switched off</h2>
      <p>While they are off, no extension runs and none can be installed. Extensions are features made by other people. They run in a sealed box and can only do what you allow.</p>
      <div class="row"><button type="button" class="primary" onclick={() => settings.setExtensions(true)}>Turn on extensions</button></div>
    </section>
  {:else}
  <p class="lead">Extensions add features to InkAlly. Each one asks for what it needs, and you decide. Nothing is installed unless you choose a file yourself.</p>

  {#if error}<div class="err" role="alert">{error}</div>{/if}
  {#if notice}<div class="ok" role="status">{notice}</div>{/if}

  {#if staged}
    {@const m = staged.manifest}
    <section class="prompt" aria-labelledby="ip-h">
      <h2 id="ip-h">{staged.installed_version ? `Update ${m.name}?` : `Install ${m.name}?`}</h2>
      <p class="muted">{m.name} {m.version}{staged.installed_version ? ` (you have ${staged.installed_version})` : ''} · by {m.author} · {staged.dev ? 'from a folder on this computer (developer extension)' : 'from a file on this computer'}</p>
      {#if staged.dev}<p class="warn">Loaded from a folder, so it has not been checked or signed by anyone. Only load folders you wrote or trust. Loading the same folder again replaces the files and keeps your permissions.</p>{/if}
      <p>{m.description}</p>
      {#if staged.asks_for_more}<p class="warn">This update asks for something the version you have did not.</p>{/if}
      {#if m.permissions.length === 0}
        <p>It does not ask for any permissions.</p>
      {:else}
        <p><strong>It would be allowed to:</strong></p>
        <ul class="perms">
          {#each m.permissions as r (r.permission)}
            <li>
              <label><input type="checkbox" checked={approval.accepted.has(r.permission)} disabled={r.permission === 'book.changes' && !approval.accepted.has('book.read')} onchange={() => (approval = toggle(approval, r.permission))} /> {describePermission(r.permission, r.scope)}</label>
            </li>
          {/each}
        </ul>
        {#if m.permissions.some((r) => r.scope === 'chosen' && approval.accepted.has(r.permission))}
          <fieldset class="worlds">
            <legend>Which books?</legend>
            {#each worlds as w (w.id)}
              <label><input type="checkbox" checked={approval.worlds.includes(w.id)} onchange={(e) => (approval = { ...approval, worlds: e.currentTarget.checked ? [...approval.worlds, w.id] : approval.worlds.filter((x) => x !== w.id) })} /> {w.name}</label>
            {:else}
              <p class="muted">You have no books yet.</p>
            {/each}
          </fieldset>
        {/if}
      {/if}
      <p class="muted">Extensions run in a sealed box and can only do what you allow here. You can change this later.</p>
      <label class="inline"><input type="checkbox" bind:checked={enableOnInstall} /> Switch it on now</label>
      <div class="row">
        <button type="button" class="primary" disabled={busy || stagedNeedsWorlds} onclick={confirmInstall}>{staged.installed_version ? 'Update' : 'Install'}</button>
        <button type="button" onclick={cancelInstall}>Cancel</button>
      </div>
      {#if stagedNeedsWorlds}<p class="muted">Choose at least one book, or untick the permission to read books.</p>{/if}
    </section>
  {:else}
    <div class="row">
      <button type="button" class="primary" disabled={busy} onclick={() => pick()}>Install from file…</button>
      <button type="button" disabled={busy} onclick={() => pick(true)}>Load unpacked folder…</button>
    </div>
  {/if}

  {#if list === null}
    <p class="muted">Loading…</p>
  {:else if list.length === 0}
    <p class="muted">No extensions are installed.</p>
  {:else}
    <ul class="cards">
      {#each list as x (x.id)}
        <li class="card" data-testid={`ext-${x.id}`}>
          <div class="head">
            <div>
              <h2>{x.name} <span class="ver">{x.version}</span>{#if x.source === 'dev'} <span class="devbadge">Developer</span>{/if}</h2>
              <p class="muted">by {x.manifest.author}</p>
            </div>
            <label class="switch"><input type="checkbox" checked={x.enabled} onchange={(e) => setEnabled(x, e.currentTarget.checked)} /> {x.enabled ? 'On' : 'Off'}</label>
          </div>
          <p>{x.manifest.description}</p>
          {#if x.pending_version}<p class="warn">Version {x.pending_version} is waiting for your approval.</p>{/if}
          {#if x.last_error}<p class="warn">{x.last_error}</p>{/if}
          {#if x.grants.length}
            <p class="muted">Allowed to:</p>
            <ul class="grants">{#each x.grants as g (g.permission)}<li>{describeGrant(g, worldName)}</li>{/each}</ul>
          {:else}
            <p class="muted">Not allowed to do anything yet.</p>
          {/if}
          <div class="row">
            {#if x.enabled && x.grants.some((g) => g.permission === 'ui')}
              {#each x.manifest.contributes.surfaces.filter((sf) => sf.type === 'page') as sf (sf.id)}
                <a class="btnlink" href={`/extensions/view?id=${encodeURIComponent(x.id)}&surface=${encodeURIComponent(sf.id)}`}>Open {sf.title}</a>
              {/each}
            {/if}
            {#if x.manifest.contributes.settings.length}
              <button type="button" aria-expanded={openSettings === x.id} onclick={() => (openSettings = openSettings === x.id ? null : x.id)}>Settings</button>
            {/if}
            {#if x.manifest.permissions.length}<button type="button" onclick={() => (editing?.id === x.id ? (editing = null) : startEdit(x))}>Permissions…</button>{/if}
            <button type="button" onclick={() => (removing = x)}>Remove…</button>
          </div>
          {#if editing?.id === x.id}
            <fieldset class="edit" aria-label={`Permissions for ${x.name}`}>
              <legend>What {x.name} may do</legend>
              {#each x.manifest.permissions as r (r.permission)}
                <label class="inline"><input type="checkbox" checked={editApproval.accepted.has(r.permission)} disabled={r.permission === 'book.changes' && !editApproval.accepted.has('book.read')} onchange={() => (editApproval = toggle(editApproval, r.permission))} /> {describePermission(r.permission, r.scope)}</label>
              {/each}
              {#if x.manifest.permissions.some((r) => r.scope === 'chosen' && editApproval.accepted.has(r.permission))}
                <fieldset class="worlds">
                  <legend>Which books?</legend>
                  {#each worlds as w (w.id)}
                    <label><input type="checkbox" checked={editApproval.worlds.includes(w.id)} onchange={(e) => (editApproval = { ...editApproval, worlds: e.currentTarget.checked ? [...editApproval.worlds, w.id] : editApproval.worlds.filter((id) => id !== w.id) })} /> {w.name}</label>
                  {/each}
                </fieldset>
              {/if}
              <p class="muted">Changes apply straight away, even while the extension is open.</p>
              {#if editNeedsWorlds}<p class="muted">Choose at least one book, or untick the permission to read books.</p>{/if}
              <div class="row">
                <button type="button" class="primary" disabled={busy || editNeedsWorlds} onclick={saveEdit}>Save</button>
                <button type="button" onclick={() => (editing = null)}>Cancel</button>
              </div>
            </fieldset>
          {/if}
          {#if openSettings === x.id}<SettingsForm id={x.id} fields={x.manifest.contributes.settings} {api} />{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if removing}
    <div class="scrim">
    <div class="prompt dialog" role="alertdialog" aria-modal="true" aria-labelledby="rm-h">
      <h2 id="rm-h">Remove {removing.name}?</h2>
      <p>The extension is deleted from this computer. Your books are not touched.</p>
      <label class="inline"><input type="checkbox" bind:checked={keepData} /> Keep the data it saved, in case I install it again</label>
      <div class="row">
        <button type="button" class="primary" onclick={confirmRemove}>Remove</button>
        <button type="button" onclick={() => (removing = null)}>Cancel</button>
      </div>
    </div>
    </div>
  {/if}
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 0; font-size: 1.05rem; }
  p { margin: 0.3rem 0; }
  ul { margin: 0.3rem 0; padding-left: 1.2rem; }
  .cards { list-style: none; padding: 0; display: grid; gap: 0.8rem; margin-top: 1rem; }
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dialog { max-width: 28rem; margin: 0; box-shadow: 0 8px 30px rgb(0 0 0 / 0.3); }
  .card, .prompt { border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); padding: 0.8rem 1rem; margin: 0.8rem 0; }
  .head { display: flex; justify-content: space-between; gap: 1rem; align-items: flex-start; }
  .ver { color: var(--muted); font-weight: 400; font-size: 0.85rem; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .devbadge { font-size: 0.7rem; font-weight: 600; border: 1px solid var(--border); border-radius: 999px; padding: 0 0.45rem; margin-left: 0.3rem; vertical-align: middle; }
  .warn { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.3rem 0.7rem; }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.4rem 0.8rem; margin: 0.6rem 0; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); margin: 0.6rem 0; }
  .perms { list-style: none; padding: 0; }
  .grants { margin-top: 0; }
  .worlds { border: 1px solid var(--border); border-radius: var(--radius); margin: 0.5rem 0; display: grid; gap: 0.2rem; }
  .inline { display: block; margin: 0.4rem 0; }
  .edit { border: 1px solid var(--border); border-radius: var(--radius); margin: 0.6rem 0; padding: 0.4rem 0.8rem; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; margin-top: 0.6rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  .btnlink { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; text-decoration: none; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button:disabled { opacity: 0.5; cursor: default; }
</style>
