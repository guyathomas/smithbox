<!-- A list of lines that were found. A click shows one in the view, and Backspace over the blocks leads back. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { t, tooltip, VirtualList } from '$lib/kit'
  import { listOutdated, useEmevd } from '../ui/shared.svelte'

  interface Props {
    source: 'emevd/search' | 'emevd/callers' | 'emevd/mass-edit' | 'emevd/problems'
    label: string
    /** Which ones, beside the view. */
    args: Record<string, unknown>
    /** Left out: where, and what there. */
    row?: Snippet<[ListRow]>
  }

  let { source, label, args, row = found }: Props = $props()

  const { api, view } = useEmevd()
  const changed = listOutdated(api.id, () => view.view)
</script>

{#snippet found({ cells: [where, what] }: ListRow)}
  <span class="kit-cut" {@attach tooltip({ text: `${where}\n${what}\n\n${t('EMEVD_Scan_Hit_TT')}`, wide: true })}>
    {where} <span class="what">{what}</span>
  </span>
{/snippet}

<div class="list">
  <VirtualList
    {source}
    args={{ view: view.view, ...args }}
    {label}
    {row}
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
