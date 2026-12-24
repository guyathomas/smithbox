<!-- A list about rows of any param. A click shows the row in the view. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { SearchField, t, tooltip, VirtualList } from '$lib/kit'
  import { useView } from '$lib/shell'
  import { listOutdated, rowHeight } from '../ui_shell_lists/shared'

  interface Props {
    source: 'param/structured/matches' | 'param/structured/changes'
    label: string
    /** What makes it another list. */
    args: Record<string, number>
    /** Left out: all rows are shown. */
    filter?: { search: string; exact: boolean }
  }

  let { source, label, args, filter = $bindable() }: Props = $props()

  const api = useProject()
  const view = useView()
  const outdated = listOutdated(api.id, () => view.view)
</script>

{#snippet line(row: ListRow)}
  <!-- In a narrow panel the end is cut off, which is what changes -->
  {const tip = $derived(`${row.cells[0]}\n\n${t('PARAM_StructuredMassEdit_Jump_TT')}`)}
  <span class="kit-cut text" {@attach tooltip({ text: tip, wide: true })}>{row.cells[0]}</span>
{/snippet}

{#if filter}
  <SearchField
    value={filter.search}
    exact={filter.exact}
    onfilter={(search, exact) => void (filter = { search, exact })}
  />
{/if}
<div class="list">
  <VirtualList
    {source}
    args={{ view: view.view, ...filter, ...args }}
    {label}
    row={line}
    {rowHeight}
    multiple={false}
    {outdated}
  />
</div>

<style>
  /* Two spaces are between its parts */
  .text {
    white-space: pre;
  }

  .list {
    display: flex;
    flex-direction: column;
    height: 18rem;
  }
</style>
