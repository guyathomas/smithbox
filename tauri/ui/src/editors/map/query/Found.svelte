<!-- A list of map objects. A click selects one, which loads its map if needed. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { onEvent, type Event, type ListRow } from '$lib/api'
  import { afterSelecting, SearchField, t, tooltip, VirtualList, type Outdated } from '$lib/kit'
  import { isOf, run, useMaps } from '../ui/shared.svelte'

  interface Props {
    source: 'map/search' | 'map/mass-edit/matches' | 'map/mass-edit/changes' | 'map/mass-edit/skips'
    label: string
    /** What makes it another list. */
    args: Record<string, unknown>
    /** Without one it has no search. */
    filter?: { search: string; exact: boolean }
  }

  let { source, label, args, filter = $bindable() }: Props = $props()

  const { api, view, shared } = useMaps()

  // They stay what they were, but for those that are selected
  function outdated(event: Event): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'list'
    return isOf(event, api.id, view.view) ? 'rows' : undefined
  }

  /** The object of a click is selected once its map is there, maybe in the view that has it. */
  let isGoing = false
  onDestroy(
    onEvent('view-changed', ({ project, editor, view, change }) => {
      if (!isGoing || project !== api.id || editor !== 'map' || change !== 'Selection') return
      isGoing = false
      shared.wanted[view] = { object: null }
    }),
  )
  function reveal(event: MouseEvent) {
    if (!(event.target as Element).closest('[role=option]')) return
    isGoing = true
    // One that is selected already changes nothing
    run(afterSelecting(() => Promise.resolve(void (shared.wanted[view.view] = { object: null }))))
  }
</script>

{#snippet line(row: ListRow)}
  {const [text = '', alias = ''] = $derived(row.cells)}
  <!-- In a narrow panel the end is cut off, where the value is -->
  {const tip = $derived([text, alias, t('MAP_SearchTool_Jump_TT')].filter(Boolean).join('\n\n'))}
  <span class="kit-cut text" {@attach tooltip({ text: tip, wide: true })}>{text}</span>
{/snippet}

{#if filter}
  <SearchField
    value={filter.search}
    exact={filter.exact}
    onfilter={(search, exact) => void (filter = { search, exact })}
  />
{/if}
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="list" onclick={reveal}>
  <VirtualList {source} args={{ view: view.view, ...filter, ...args }} {label} row={line} multiple={false} {outdated} />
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
