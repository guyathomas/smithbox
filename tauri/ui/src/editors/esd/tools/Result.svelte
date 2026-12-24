<!-- A list of blocks that were found. A click shows one in the view, and Backspace over the blocks leads back. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { tooltip, VirtualList } from '$lib/kit'
  import { listOutdated, type Esd } from '../ui/shared.svelte'

  interface Props {
    esd: Esd
    source: 'esd/search' | 'esd/callers'
    label: string
    /** Which ones, beside the view. */
    args?: Record<string, unknown>
  }

  let { esd, source, label, args = {} }: Props = $props()

  const { api, view } = $derived(esd)
  const changed = $derived(listOutdated(api.id, () => view.view))
</script>

{#snippet found({ cells: [where, what] }: ListRow)}
  <span class="kit-cut" {@attach tooltip({ text: [where, what].filter(Boolean).join('\n'), wide: true })}>
    {where} <span class="what">{what}</span>
  </span>
{/snippet}

<div class="list">
  <VirtualList
    {source}
    args={{ view: view.view, ...args }}
    {label}
    row={found}
    multiple={false}
    outdated={(event) =>
      changed(event) ?? (event.kind === 'view-changed' && event.view === view.view ? 'rows' : undefined)}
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

  .what {
    color: var(--kit-muted);
  }
</style>
