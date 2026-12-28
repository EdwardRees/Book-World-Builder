<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { localAiApi } from './api';
  import { chatModelLabel, diskNote, formatBytes, percent, pollInterval, progressLine, toErrorInfo } from './view';
  import type { AiErrorInfo, AiStatus, ChatChoices, LocalAiApi, PullEvent } from './types';

  let { api = localAiApi }: { api?: LocalAiApi } = $props();

  let status = $state<AiStatus | null>(null);
  let checking = $state(true);
  let pulling = $state(false);
  let progress = $state<Extract<PullEvent, { kind: 'progress' }> | null>(null);
  let paused = $state(false);
  /** A failed status check, and a failed download. Kept apart: re-checking status must not erase a download failure. */
  let statusError = $state<AiErrorInfo | null>(null);
  let pullError = $state<AiErrorInfo | null>(null);
  let chooseError = $state<AiErrorInfo | null>(null);
  const error = $derived(pullError ?? chooseError ?? statusError);
  let choices = $state<ChatChoices | null>(null);
  let choosing = $state(false);
  let picker = $state<HTMLFieldSetElement>();
  /** The radio the user has selected but not yet confirmed; null means the model in use. */
  let pick = $state<string | null>(null);
  const picked = $derived(pick ?? choices?.selected ?? '');
  /** Under the memory floor there is no recommendation, but a model already installed can still be chosen. */
  const lowMemory = $derived(status?.state === 'unavailable' && status.reason === 'too_little_memory');
  const canChoose = $derived(status?.state === 'ready' || (status?.state === 'needs_setup' && status.step === 'download_models') || lowMemory);
  /** The installed models, plus the selected one if the list left it out, so the current choice is always visible. */
  const options = $derived(
    choices
      ? choices.models.some((m) => m.tag === choices!.selected) || !choices.selected
        ? choices.models.map((m) => ({ tag: m.tag, label: chatModelLabel(m), recommended: m.recommended }))
        : [{ tag: choices.selected, label: choices.selected, recommended: false }, ...choices.models.map((m) => ({ tag: m.tag, label: chatModelLabel(m), recommended: m.recommended }))]
      : []
  );
  let startTried = false;
  let timer: ReturnType<typeof setInterval> | undefined;
  let alive = true;

  async function refresh() {
    try {
      status = await api.status();
      statusError = null;
    } catch (e) {
      statusError = toErrorInfo(e);
    } finally {
      checking = false;
    }
    if (canChoose) await loadChoices();
    else choices = null;
    // Ollama is installed but closed: try to open it once, without asking the user to do anything.
    if (status?.state === 'needs_setup' && status.step === 'start_ollama' && !startTried) {
      startTried = true;
      void api.startOllama().catch(() => {});
    }
  }

  async function loadChoices() {
    try {
      choices = await api.chatChoices();
    } catch (e) {
      // Under the memory floor, a list that cannot be read (Ollama not running) just means there is nothing to offer.
      if (lowMemory) choices = null;
      else statusError = toErrorInfo(e);
    }
  }

  /** After a change the pressed button may be disabled (and so has lost focus); put focus somewhere sensible. */
  async function refocus(el: HTMLElement | undefined) {
    await tick();
    if (el && !(el as HTMLButtonElement).disabled && el.isConnected) el.focus();
    else picker?.querySelector<HTMLInputElement>('input[type="radio"]:checked')?.focus();
  }

  async function choose(tag: string | null, from?: HTMLElement) {
    if (choosing) return;
    choosing = true;
    chooseError = null;
    pullError = null;
    try {
      await api.setChatModel(tag);
    } catch (e) {
      chooseError = toErrorInfo(e);
    }
    // Status first, then the list: the backend may have fallen back to the recommended model.
    if (alive) await refresh();
    pick = null;
    choosing = false;
    if (alive) await refocus(from);
  }

  onMount(() => void refresh());
  onDestroy(() => {
    alive = false;
    clearInterval(timer);
  });

  // Keep checking while the user does something outside the app (installing or opening Ollama), then move on by itself.
  $effect(() => {
    clearInterval(timer);
    const ms = pulling ? null : pollInterval(status);
    if (ms) timer = setInterval(() => void refresh(), ms);
    return () => clearInterval(timer);
  });

  async function download() {
    pullError = null;
    chooseError = null;
    paused = false;
    pulling = true;
    progress = null;
    try {
      await api.pull((e) => {
        if (!alive) return;
        if (e.kind === 'progress') progress = e;
      });
    } catch (e) {
      const info = toErrorInfo(e);
      if (info.code === 'cancelled') paused = true;
      else pullError = info;
    } finally {
      pulling = false;
    }
    if (alive) await refresh();
  }

  async function pause() {
    await api.cancelPull();
  }

  const open = (url: string) => api.openUrl(url).catch(() => {});
  const pct = $derived(progress ? percent(progress.overall_completed, progress.overall_total) : 0);
</script>

<main>
  <h1>Local AI</h1>
  <p class="lead">Some extensions can answer questions about your book using an AI that runs on this computer. Your writing
    never leaves it: nothing is sent over the internet.</p>

  <div aria-live="polite">
    {#if error}
      <div class="err" role="alert">
        <p>{error.message}</p>
        {#if error.detail}<details><summary>Details</summary><code>{error.detail}</code></details>{/if}
      </div>
    {/if}

    {#if checking && !status}
      <p class="muted">Checking…</p>
    {:else if status?.state === 'ready'}
      <section class="ok" aria-labelledby="h-ready" data-testid="ready">
        <h2 id="h-ready">Local AI is ready</h2>
        <p>The AI models are installed and running on this computer.</p>
      </section>
    {:else if status?.state === 'unavailable'}
      <section class="warn" aria-labelledby="h-un" data-testid="unavailable">
        <h2 id="h-un">Local AI isn't available</h2>
        {#if status.reason === 'too_little_memory'}
          <p>This computer has about {status.ram_gb} GB of memory, and local AI needs at least {status.needed_gb} GB.
            Extensions that need it stay installed but switched off. Everything else in InkAlly works as usual.</p>
          <p>If Ollama is running and you already have a chat model installed, you can choose it below. InkAlly may then
            still download the small reading model (about 274 MB). Larger models can be slow on this computer. If you start Ollama after opening this page, reopen it.</p>
        {:else if status.reason === 'remote_endpoint'}
          <p>Ollama is set up to run on another computer. InkAlly only uses AI on this computer, so your writing never
            leaves it, and local AI is switched off.</p>
        {:else}
          <p>Another program is using the connection that Ollama needs. Close it, or restart this computer, then come back
            to this page.</p>
        {/if}
      </section>
    {:else if status?.state === 'needs_setup'}
      {#if status.step === 'install_ollama'}
        {@const url = status.download_url}
        <section aria-labelledby="h-install" data-testid="install">
          <h2 id="h-install">Step 1 of 2: get Ollama</h2>
          <p>Local AI uses a free app called Ollama. Download it, open the installer, and finish the installation.
            This page continues by itself when Ollama is running.</p>
          <div class="row"><button class="primary" type="button" onclick={() => open(url)}>Download Ollama</button></div>
          <p class="muted">Waiting for Ollama…</p>
        </section>
      {:else if status.step === 'update_ollama'}
        {@const url = status.download_url}
        <section aria-labelledby="h-update" data-testid="update">
          <h2 id="h-update">Update Ollama</h2>
          <p>The Ollama on this computer (version {status.found}) is too old for InkAlly. Download the newest version and
            install it over the old one. This page continues by itself.</p>
          <div class="row"><button class="primary" type="button" onclick={() => open(url)}>Download Ollama</button></div>
        </section>
      {:else if status.step === 'start_ollama'}
        <section aria-labelledby="h-start" data-testid="start">
          <h2 id="h-start">Starting Ollama…</h2>
          <p>Ollama is installed but isn't running. InkAlly is opening it. If nothing happens in a few seconds, open the
            Ollama app yourself (from your Applications folder or Start menu). This page continues by itself.</p>
          <div class="row"><button type="button" onclick={() => api.startOllama().catch(() => {})}>Try to open it again</button></div>
        </section>
      {:else if status.step === 'download_models'}
        {@const note = diskNote(status.total_bytes, status.free_disk_bytes)}
        <section aria-labelledby="h-dl" data-testid="download">
          <h2 id="h-dl">Step 2 of 2: download the AI</h2>
          {#if pulling}
            <p>{progress ? progressLine(progress) : 'Getting ready…'}</p>
            <progress max="100" value={pct} aria-label="Download progress">{pct}%</progress>
            <p class="muted">{pct}%{#if progress}, {formatBytes(progress.overall_completed)} of {formatBytes(progress.overall_total)}{/if}.
              You can pause and carry on later; nothing is lost.</p>
            <div class="row"><button type="button" onclick={pause}>Pause</button></div>
          {:else}
            <p>InkAlly picked the AI that suits this computer. It's a one-time download of about
              {formatBytes(status.total_bytes)}. {note.text}</p>
            {#if paused}<p class="muted">Paused. It carries on from where it stopped.</p>{/if}
            <div class="row">
              <button class="primary" type="button" onclick={download} disabled={!note.enough}>{paused || pullError ? 'Resume download' : 'Download'}</button>
            </div>
          {/if}
        </section>
      {/if}
    {/if}

    {#if canChoose && choices && choices.fell_back_from}
      <p class="muted" data-testid="fell-back">The model you chose, {choices.fell_back_from}, is no longer installed.
        {#if lowMemory}No chat model is chosen now. You can choose another one you have installed below.{:else}InkAlly went back to the recommended one.{/if}</p>
    {/if}

    {#if canChoose && choices && !pulling}
      <details class="advanced" data-testid="advanced">
        <summary>Advanced: choose the chat model</summary>
        <p class="muted">Extensions that answer questions will use this model. Larger models need more memory and can be slow.</p>
        <p data-testid="in-use">{#if !choices.selected}In use: none yet. Choose a model you already have installed.{:else}In use: {choices.selected} ({choices.custom ? 'your choice' : 'recommended for this computer'}){/if}</p>
        <fieldset bind:this={picker}>
          <legend class="sr">Chat model</legend>
          {#each options as o (o.tag)}
            <label class="opt">
              <input type="radio" name="chat-model" value={o.tag} checked={o.tag === picked} onchange={() => (pick = o.tag)} />
              <span>{o.label}</span>
            </label>
          {/each}
        </fieldset>
        <div class="row">
          <button type="button" onclick={(e) => void choose(options.find((o) => o.tag === picked)?.recommended ? null : picked, e.currentTarget)} disabled={choosing || picked === choices.selected}>Use this model</button>
          {#if !lowMemory}
            <button type="button" onclick={(e) => void choose(null, e.currentTarget)} disabled={!choices.custom || choosing}>Use the recommended model</button>
          {/if}
        </div>
      </details>
    {/if}
  </div>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 0.5rem 0 0.5rem; font-size: 1rem; }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; margin-top: 0.6rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  progress { width: 100%; height: 0.8rem; accent-color: var(--accent); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); margin: 0.6rem 0; }
  .err code { word-break: break-all; }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .advanced { margin: 1rem 0; }
  .advanced summary { cursor: pointer; }
  fieldset { border: none; margin: 0.5rem 0 0; padding: 0; }
  .opt { display: flex; gap: 0.5rem; align-items: center; padding: 0.15rem 0; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  .warn { border-left: 3px solid var(--border); background: var(--surface); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
</style>
