<!-- A list about files, groups, fields or values. A click shows it in the view, which opens the file. -->
<script lang="ts">
  import { useProject, type Event, type ListRow } from '$lib/api'
  import { SearchField, t, tooltip, VirtualList, type Outdated } from '$lib/kit'
  import { useView } from '$lib/shell'

  interface Props {
    source: 'gparam/search' | 'gparam/mass-edit/matches' | 'gparam/mass-edit/changes'
    label: string
    /** What makes it another list. */
    args: Record<string, unknown>
    /** Left out: all rows are shown. */
    filter?: { search: string; exact: boolean }
  }

  let { source, label, args, filter = $bindable() }: Props = $props()

  const api = useProject()
  const view = useView()

  // They stay what they were, but for the one that the view shows
  function outdated(event: Event): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'list'
    const isShown = event.kind === 'view-changed' && event.project === api.id && event.editor === 'gparam'
    return isShown && event.view === view.view && event.change !== 'Closed' ? 'rows' : undefined
  }
</script>

{#snippet line(row: ListRow)}
  <!-- In a narrow panel the end is cut off, where the value is -->
  {const tip = $derived(`${row.cells[0]}\n\n${t('GPARAM_SearchTool_Jump_TT')}`)}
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
    args={{ view: view.view, search: '', exact: false, ...filter, ...args }}
    {label}
    row={line}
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
    flex: 1 0 16rem;
    flex-direction: column;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }
</style>
