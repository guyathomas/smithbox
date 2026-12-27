<!-- The files of a kind, or the maps that have a list. A click picks one. -->
<script lang="ts">
  import { useProject, type Event, type ListRow } from '$lib/api'
  import { EmptyState, SearchField, t, VirtualList } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MapListFileKind } from '../../../bindings/ed-maptools/list_files'
  import { isOf } from '../ui/shared.svelte'
  import { choicesOf } from './files.svelte'

  interface Props {
    source: string
    kind: MapListFileKind
    label: string
    placeholder: string
    /** What a row shows after its name, the mark of an unsaved one, and why it stands out. */
    about: (cells: string[]) => { more: string; mark: string; problem?: string }
  }

  let { source, kind, label, placeholder, about }: Props = $props()

  const api = useProject()
  const view = useView()
  const choices = $derived(choicesOf(api.id, view.view))
  const search = $derived(choices.search[kind] ?? '')

  const outdated = (event: Event) =>
    isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id) ? 'list' : undefined
</script>

<div class="search">
  <SearchField
    value={search}
    label={placeholder}
    {placeholder}
    onfilter={(search) => void (choices.search[kind] = search)}
  />
</div>
<div class="list">
  <VirtualList {source} args={{ view: view.view, search }} {label} multiple={false} {outdated}>
    {#snippet row({ cells }: ListRow)}
      {const { more, mark, problem } = $derived(about(cells))}
      <span class={{ invalid: problem }} title={problem}>{cells[0]}{mark ? ` ${mark}` : ''}</span>
      <span class="more kit-cut">{more}</span>
    {/snippet}
    {#snippet empty()}<EmptyState title={t(search ? 'KIT_No_Matches' : 'MAPLST_No_Entries')} />{/snippet}
  </VirtualList>
</div>

<style>
  .list {
    display: flex;
    flex: none;
    flex-direction: column;
    height: 12rem;
    min-height: 0;
  }

  .invalid {
    color: var(--ImGui_Warning_Text_Color);
  }

  .more {
    margin-left: 0.6rem;
    color: var(--kit-muted);
  }

  /* It would grow in height */
  .search {
    display: flex;
    flex: none;
  }
</style>
