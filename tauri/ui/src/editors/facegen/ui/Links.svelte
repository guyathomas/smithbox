<!-- Characters, each a link to its row in the Param Editor. -->
<script lang="ts">
  import { Rows, t, tooltip } from '$lib/kit'
  import type { FaceRow } from '../../../bindings/ed-facegen/facegen_core'

  interface Props {
    rows: { row: FaceRow; note?: string }[]
    label: string
    tip: string
    onopen: (row: FaceRow) => void
    /** What a button at the end of a line does. */
    button?: import('svelte').Snippet<[number]>
  }

  let { rows, label, tip, onopen, button }: Props = $props()
</script>

{#snippet line(at: number)}
  {const link = $derived(rows[at])}
  {#if link}
    <span class="line">
      <button type="button" class="kit-cut" onclick={() => onopen(link.row)} {@attach tooltip(tip)}>
        {link.row.param}: {link.row.label}
        {#if link.note}<span class="note">{link.note}</span>{/if}
      </button>
      {@render button?.(at)}
    </span>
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

  .note {
    color: var(--kit-muted);
  }
</style>
