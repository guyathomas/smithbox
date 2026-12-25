<!-- What a search or a mass edit has found, or what the latter will do. A click goes there, which opens the source. -->
<script lang="ts">
  import { useProject, type Event, type ListRow } from '$lib/api'
  import { SearchField, t, tooltip, VirtualList, type Outdated } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { Finder } from '../../../bindings/ed-tae/tae_edit'
  import { run } from '../ui/shared.svelte'

  interface Props {
    source?: 'tae/found' | 'tae/mass-edit/plan'
    finder: Finder
    label: string
    filter: { text: string; exact: boolean }
    /** How many the filter leaves. */
    count?: number
  }

  let { source = 'tae/found', finder, label, filter = $bindable(), count = $bindable() }: Props = $props()

  const api = useProject()
  const view = useView()

  const tasks = ['tae/search', 'tae/mass-edit/find', 'tae/mass-edit/plan']
  function outdated(event: Event): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'list'
    // They are listed as they are found
    if (event.kind === 'task') return event.project === api.id && tasks.includes(event.command) ? 'list' : undefined
    const isShown = event.kind === 'view-changed' && event.project === api.id && event.editor === 'tae'
    return isShown && event.view === view.view && event.change !== 'Closed' ? 'rows' : undefined
  }
  const show = (row: ListRow) => run(api.startTask('tae/found/show', { view: view.view, finder, found: row.id }).done)
</script>

{#snippet line(row: ListRow)}
  <button type="button" tabindex="-1" onclick={() => show(row)}>
    <span {@attach tooltip({ text: `${row.cells[0]}\n\n${t('TAE_SearchTool_Jump_TT')}`, wide: true })}>
      {row.cells[0]}
    </span>
  </button>
{/snippet}

<SearchField
  value={filter.text}
  exact={filter.exact}
  onfilter={(text, exact) => void (filter = { text, exact })}
  {label}
/>
<div class="list">
  <VirtualList
    {source}
    args={{ view: view.view, finder, filter: filter.text, exact: filter.exact }}
    {label}
    row={line}
    selectable={false}
    onactivate={show}
    {outdated}
    bind:count
  />
</div>

<style>
  .list {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  button {
    flex: 1;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  /* Two spaces are between its parts */
  span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }
</style>
