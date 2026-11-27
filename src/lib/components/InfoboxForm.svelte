<script lang="ts">
  /** The editable infobox: one input per template field, by kind. Values are saved on change. */
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import ListFieldEditor from '$lib/components/ListFieldEditor.svelte';
  import { fieldText, humanizeKey, isListValue, listItems, orphanFields, withField, withFieldValue, withListItems, type EntryTemplate } from '$lib/templates';
  import type { EntrySummary, TemplateField } from '$lib/types';

  let {
    template,
    fields,
    allEntries,
    onchange
  }: {
    template: EntryTemplate;
    fields: Record<string, unknown>;
    allEntries: EntrySummary[];
    onchange: (fields: Record<string, unknown>) => void;
  } = $props();

  const uid = $props.id();
  const orphans = $derived(orphanFields(fields, template));

  const candidates = (f: TemplateField) =>
    f.entry_types?.length ? allEntries.filter((e) => f.entry_types!.includes(e.type)) : allEntries;
  const set = (f: TemplateField, raw: string) => onchange(withFieldValue(fields, f, raw));
</script>

<fieldset class="infobox">
  <legend>{template.name} details</legend>
  {#each template.fields as f (f.key)}
    {#if f.kind === 'list'}
      <ListFieldEditor label={f.label} help={f.help} value={listItems(fields, f.key)}
                       onchange={(items) => onchange(withListItems(fields, f.key, items))} />
    {:else if f.kind === 'entry-link'}
      <div class="block">
        <EntryPicker label={f.label} entries={candidates(f)} value={fieldText(fields, f.key) || null}
                     placeholder={f.placeholder ?? 'None'} onchange={(id) => set(f, id ?? '')} />
        {#if f.help}<p class="help">{f.help}</p>{/if}
      </div>
    {:else}
      <label class="block" for="{uid}-{f.key}">{f.label}
        {#if f.kind === 'longtext'}
          <textarea id="{uid}-{f.key}" rows="2" value={fieldText(fields, f.key)} placeholder={f.placeholder}
                    onchange={(e) => set(f, e.currentTarget.value)}></textarea>
        {:else if f.kind === 'select'}
          {@const cur = fieldText(fields, f.key)}
          <select id="{uid}-{f.key}" value={cur} onchange={(e) => set(f, e.currentTarget.value)}>
            <option value="">Not set</option>
            {#each f.options ?? [] as o}<option value={o}>{o}</option>{/each}
            {#if cur && !(f.options ?? []).includes(cur)}<option value={cur}>{cur} (no longer an option)</option>{/if}
          </select>
        {:else if f.kind === 'number'}
          <input id="{uid}-{f.key}" type="text" inputmode="decimal" value={fieldText(fields, f.key)} placeholder={f.placeholder}
                 onchange={(e) => set(f, e.currentTarget.value)} />
        {:else}
          <input id="{uid}-{f.key}" value={fieldText(fields, f.key)} placeholder={f.placeholder}
                 onchange={(e) => set(f, e.currentTarget.value)} />
        {/if}
        {#if f.help}<span class="help">{f.help}</span>{/if}
      </label>
    {/if}
  {/each}

  {#if orphans.length}
    <p class="help">These details were filled in under another template. They are kept and still shown on the wiki page.</p>
    {#each orphans as [key, value] (key)}
      <label class="block" for="{uid}-x-{key}">{humanizeKey(key)}
        <input id="{uid}-x-{key}" {value} readonly={isListValue(fields[key])} onchange={(e) => onchange(withField(fields, key, e.currentTarget.value))} />
      </label>
    {/each}
  {/if}
</fieldset>

<style>
  fieldset.infobox { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.6rem * var(--density)); }
  legend { font-size: 0.85rem; padding: 0 0.4rem; }
  label.block { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input:not([type='checkbox']), select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  textarea { resize: vertical; font-family: inherit; }
  .help { margin: 0.15rem 0 0; font-size: 0.8rem; color: var(--muted); }
</style>
