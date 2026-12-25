<!-- A list about objects that were found, with a search over it. A click shows the object. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { SearchField, t, tooltip, VirtualList } from '$lib/kit'
  import type { OfBehaviorEditTool } from '../../../bindings/ed-havok/behavior_tools'

  interface Props {
    source: 'behavior/edit/matches' | 'behavior/assign/rows' | 'behavior/mass-edit/changes'
    of: OfBehaviorEditTool
    /** Of what was found, or of a plan. */
    id: number
    label: string
    filter: { search: string; exact: boolean }
    /** Before the text, which is the last cell. */
    before?: Snippet<[string[]]>
  }

  let { source, of, id, label, filter = $bindable(), before }: Props = $props()
</script>

{#snippet line({ cells }: ListRow)}
  {const text = $derived(cells.at(-1) ?? '')}
  <!-- In a narrow panel the end is cut off, where the value is -->
  <span class="kit-cut text" {@attach tooltip({ text: `${text}\n\n${t('HAVOK_Scan_Result_TT')}`, wide: true })}>
    {@render before?.(cells)}{text}
  </span>
{/snippet}

<SearchField
  value={filter.search}
  exact={filter.exact}
  onfilter={(search, exact) => void (filter = { search, exact })}
/>
<div class="list">
  <VirtualList
    {source}
    args={{ ...of, id, text: filter.search, exact: filter.exact }}
    {label}
    row={line}
    multiple={false}
  />
</div>

<style>
  /* Two spaces are between its parts */
  .text {
    white-space: pre;
  }
</style>
