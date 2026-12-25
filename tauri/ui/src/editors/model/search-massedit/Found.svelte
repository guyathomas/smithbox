<!-- A list about models and objects. A click shows it in the view, which loads the model. -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { onEvent, type Event, type ListRow } from '$lib/api'
  import { afterSelecting, SearchField, t, tooltip, VirtualList, type Outdated } from '$lib/kit'
  import { isOf, run, useModels } from '../ui/shared.svelte'

  interface Props {
    source: 'model/search' | 'model/mass-edit/matches' | 'model/mass-edit/changes'
    label: string
    /** What makes it another list. */
    args: Record<string, unknown>
    filter: { search: string; exact: boolean }
  }

  let { source, label, args, filter = $bindable() }: Props = $props()

  const { api, view, shared } = useModels()

  // They stay what they were, but for the one that the view shows
  function outdated(event: Event): Outdated | undefined {
    if (event.kind === 'locale-changed') return 'list'
    return isOf(event, api.id, view.view) ? 'rows' : undefined
  }

  /** The object of a click is selected once its model is there, maybe in the view that has it. */
  let isGoing = false
  onDestroy(
    onEvent('view-changed', ({ project, editor, view, change }) => {
      if (!isGoing || project !== api.id || editor !== 'model' || change !== 'Selection') return
      isGoing = false
      shared.wanted[view] = true
    }),
  )
  function reveal() {
    isGoing = true
    // One that is selected already changes nothing
    run(afterSelecting(() => Promise.resolve(void (shared.wanted[view.view] = true))))
  }
</script>

{#snippet line(row: ListRow)}
  {const [text = '', alias = ''] = $derived(row.cells)}
  <!-- In a narrow panel the end is cut off, where the value is -->
  {const tip = $derived([text, alias, t('MODEL_SearchTool_Jump_TT')].filter(Boolean).join('\n\n'))}
  <span class="kit-cut text" {@attach tooltip({ text: tip, wide: true })}>{text}</span>
{/snippet}

<SearchField
  value={filter.search}
  exact={filter.exact}
  onfilter={(search, exact) => void (filter = { search, exact })}
/>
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
