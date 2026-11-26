<script lang="ts">
  /** Relationships and group memberships (or members, for a faction or family). */
  import { typeLabel } from '$lib/world';
  import type { CharacterMembership, EntryRelationship, GroupMember } from '$lib/types';

  let {
    relationships,
    memberships = [],
    members = [],
    href
  }: {
    relationships: EntryRelationship[];
    /** For a character: the groups they belong to. */
    memberships?: CharacterMembership[];
    /** For a faction or family: its members. */
    members?: GroupMember[];
    /** Entry page URL; the slug is unknown here, so the host looks it up from the id. */
    href: (id: string, slug?: string) => string;
  } = $props();

  const relLabel = (r: EntryRelationship) => r.label?.trim() || r.kind.replace(/_/g, ' ');
  const roleLabel = (m: { role: string | null; rank: string | null }) => [m.role, m.rank].filter(Boolean).join(', ');
</script>

{#if relationships.length}
  <section aria-labelledby="rel-h">
    <h2 id="rel-h">Relationships</h2>
    <ul>
      {#each relationships as r (r.id)}
        <li>
          <span class="kind">{relLabel(r)}{r.directional ? (r.outgoing ? ' →' : ' ←') : ''}</span>
          <a href={href(r.other_entry_id)}>{r.other_name}</a>
          <span class="type">{typeLabel(r.other_type)}</span>
          {#if r.description}<span class="desc">{r.description}</span>{/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if memberships.length}
  <section aria-labelledby="mem-h">
    <h2 id="mem-h">Memberships</h2>
    <ul>
      {#each memberships as m (m.id)}
        <li>
          <a href={href(m.group_id)}>{m.group_name}</a>
          <span class="type">{typeLabel(m.group_type)}</span>
          {#if roleLabel(m)}<span class="desc">{roleLabel(m)}</span>{/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if members.length}
  <section aria-labelledby="members-h">
    <h2 id="members-h">Members</h2>
    <ul>
      {#each members as m (m.id)}
        <li>
          <a href={href(m.character_id)}>{m.member_name}</a>
          {#if roleLabel(m)}<span class="desc">{roleLabel(m)}</span>{/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  h2 { font-size: 1.05rem; margin: 0 0 0.4rem; }
  section { margin: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.25rem; }
  a { color: var(--accent); }
  .kind { color: var(--muted); font-size: 0.85rem; margin-right: 0.4rem; text-transform: capitalize; }
  .type, .desc { font-size: 0.8rem; color: var(--muted); margin-left: 0.4rem; }
</style>
