<!-- A list of entries that were found. A click shows one in the view, which opens its container and file. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { VirtualList } from '$lib/kit'
  import { useText } from '../ui/shared.svelte'

  interface Props {
    source: 'text/search' | 'text/replace'
    label: string
    run: number
    /** Goes up when the rows are others without an event that says so. */
    round?: number
    row: Snippet<[ListRow]>
  }

  let { source, label, run, round = 0, row }: Props = $props()

  const { view } = useText()
</script>

<div class="list">
  <VirtualList
    {source}
    args={{ view: view.view, run, round }}
    {label}
    {row}
    multiple={false}
    outdated={(event, docs) =>
      event.kind === 'settings-changed' || event.kind === 'locale-changed'
        ? 'rows'
        : event.kind === 'view-changed' &&
            event.editor === 'text' &&
            event.view === view.view &&
            event.change !== 'Closed'
          ? 'rows'
          : event.kind === 'doc-changed' && event.docs.some((doc) => docs.includes(doc))
            ? 'rows'
            : undefined}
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
</style>
