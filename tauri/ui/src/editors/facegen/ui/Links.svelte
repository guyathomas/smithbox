<!-- Characters, each a link to its row in the Param Editor. -->
<script lang="ts">
  import { ContextMenu, Rows, tooltip, type MenuItem } from '$lib/kit'
  import type { FaceRow } from '../../../bindings/ed-facegen/facegen_core'

  interface Link {
    row: FaceRow
    note?: string
    current?: boolean
    tip?: string
  }

  interface Props {
    rows: Link[]
    label: string
    tip: string
    onopen: (row: FaceRow) => void
    menu?: (row: FaceRow) => MenuItem[]
    /** What a button at the end of a line does. */
    button?: import('svelte').Snippet<[number]>
  }

  let { rows, label, tip, onopen, button, menu }: Props = $props()
</script>

{#snippet show(link: Link)}
  <button
    type="button"
    class="kit-cut"
    aria-current={link.current}
    onclick={() => onopen(link.row)}
    {@attach tooltip(link.tip ?? tip)}
  >
    {link.row.param}: {link.row.label}
    {#if link.note}<span class="note">{link.note}</span>{/if}
  </button>
{/snippet}

{#snippet line(at: number)}
  {const link = $derived(rows[at])}
  {#if link}
    <div class="line">
      {#if menu}
        <ContextMenu label={link.row.label} items={() => (link && menu ? menu(link.row) : [])}>
          {@render show(link)}
        </ContextMenu>
      {:else}
        {@render show(link)}
      {/if}
      {@render button?.(at)}
    </div>
  {/if}
{/snippet}

<div class="links" style:height="{Math.min(rows.length, 12) * 1.7 + 0.2}rem">
  <Rows count={rows.length} row={line} aria-label={label} />
</div>

<style>
  .links {
    display: grid;
    overflow: hidden;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    min-width: 0;
  }

  button {
    flex: 1;
    min-width: 0;
    padding: 0.1rem 0.3rem;
    border: 0;
    background: none;
    color: var(--ImGui_AliasName_Text);
    font: inherit;
    text-align: start;
  }

  button:hover {
    text-decoration: underline;
  }

  button[aria-current='true'] {
    background: var(--ImGui_Header);
  }

  .note {
    color: var(--kit-muted);
  }
</style>
