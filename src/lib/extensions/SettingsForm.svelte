<script lang="ts">
  /** Draws an extension's settings from its manifest. The extension supplies no markup: only the field list, which is rendered here. */
  import { toExtError } from './view';
  import type { ExtensionsApi, SettingField } from './types';

  let { id, fields, api }: { id: string; fields: SettingField[]; api: ExtensionsApi } = $props();

  let values = $state<Record<string, unknown>>({});
  let errors = $state<Record<string, string>>({});
  let loaded = $state(false);

  $effect(() => {
    void api.settings(id).then((v) => {
      values = v;
      loaded = true;
    });
  });

  async function save(f: SettingField, raw: unknown) {
    try {
      values[f.key] = await api.setSetting(id, f.key, raw);
      delete errors[f.key];
    } catch (e) {
      errors[f.key] = `${f.label} ${toExtError(e).message}`;
    }
  }

  async function reset() {
    await api.resetSettings(id);
    values = await api.settings(id);
    errors = {};
  }

  const sections = $derived([...new Set(fields.map((f) => f.section ?? ''))]);
</script>

{#if loaded}
  <form class="settings" onsubmit={(e) => e.preventDefault()}>
    {#each sections as section (section)}
      <fieldset>
        {#if section}<legend>{section}</legend>{/if}
        {#each fields.filter((f) => (f.section ?? '') === section) as f (f.key)}
          {@const fid = `set-${id}-${f.key}`}
          <div class="field">
            {#if f.type === 'boolean'}
              <label for={fid}><input id={fid} type="checkbox" checked={values[f.key] === true} onchange={(e) => save(f, e.currentTarget.checked)} /> {f.label}</label>
            {:else}
              <label for={fid}>{f.label}</label>
              {#if f.type === 'choice'}
                <select id={fid} value={String(values[f.key] ?? f.default)} onchange={(e) => save(f, e.currentTarget.value)}>
                  {#each f.choices as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
                </select>
              {:else if f.type === 'string' && f.multiline}
                <textarea id={fid} rows="3" maxlength={f.maxLength ?? 500} value={String(values[f.key] ?? '')} onchange={(e) => save(f, e.currentTarget.value)}></textarea>
              {:else if f.type === 'string'}
                <input id={fid} type="text" maxlength={f.maxLength ?? 500} value={String(values[f.key] ?? '')} onchange={(e) => save(f, e.currentTarget.value)} />
              {:else}
                <input id={fid} type="number" min={f.min ?? undefined} max={f.max ?? undefined} step={f.type === 'integer' ? 1 : (f.step ?? 'any')} value={Number(values[f.key] ?? f.default)} onchange={(e) => save(f, e.currentTarget.valueAsNumber)} />
              {/if}
            {/if}
            {#if f.description}<p class="muted">{f.description}</p>{/if}
            {#if errors[f.key]}<p class="err" role="alert">{errors[f.key]}</p>{/if}
          </div>
        {/each}
      </fieldset>
    {/each}
    <button type="button" onclick={reset}>Reset to defaults</button>
  </form>
{/if}

<style>
  fieldset { border: 0; padding: 0; margin: 0 0 0.8rem; }
  legend { font-weight: 600; margin-bottom: 0.3rem; }
  .field { margin: 0.5rem 0; display: grid; gap: 0.2rem; }
  input[type='text'], input[type='number'], select, textarea { font: inherit; background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.5rem; max-width: 28rem; }
  .muted { color: var(--muted); font-size: 0.85rem; margin: 0; }
  .err { color: #b3261e; font-size: 0.85rem; margin: 0; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
</style>
