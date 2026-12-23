<!-- The text of a param or a row in the colour of the Modified Filter or of a compared project, else in that of VanillaMark
     (`PushRowDiffColors`). -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { t, tooltip, VanillaMark } from '$lib/kit'
  import type { Mark, Marks } from './marks.svelte'

  interface Props {
    marks: Marks
    row: ListRow
    /** Whether the colours for modified and added are shown. */
    enabled?: boolean
    children: Snippet
  }

  let { marks, row, enabled = true, children }: Props = $props()

  const id = $derived(row.id)
  $effect(() => marks.see(id))

  /** A conflict is more important than the filter. */
  function look(mark: Mark | undefined): { color: string; tip: string } | undefined {
    if (mark?.others === 'Conflict') return { color: '--ImGui_AuxConflict_Text', tip: 'PARAM_Compare_Conflict_TT' }
    if (mark?.filter) return { color: '--ImGui_ModifiedFilter_Text', tip: 'PARAM_ModifiedFilter_Match_TT' }
    if (mark?.others === 'Changed') return { color: '--ImGui_AuxAdded_Text', tip: 'PARAM_Compare_Changed_TT' }
    return undefined
  }
  const shown = $derived(look(marks.of(id)))
</script>

{#if shown}
  <span style:color="var({shown.color})" {@attach tooltip(t(shown.tip))}>{@render children()}</span>
{:else}
  <VanillaMark status={row.vanilla} {enabled}>{@render children()}</VanillaMark>
{/if}
