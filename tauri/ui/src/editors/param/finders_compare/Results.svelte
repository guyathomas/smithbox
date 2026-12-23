<!-- What a finder found last. Selecting a result shows it in the active view. -->
<script lang="ts">
  import { platform, useProject, type Event, type ListRow } from '$lib/api'
  import { afterSelecting, Alias, t, VirtualList, type MenuItem, type Outdated } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { FindState } from '../../../bindings/ed-param/finders_compare'
  import { infoOf, onlyField, termOf, type Column } from './finders'
  import Section from './Section.svelte'

  let { state, community }: { state: FindState; community: boolean } = $props()

  const api = useProject()
  const finder = $derived(state.search.kind)
  const info = $derived(infoOf(finder))
  const columns = $derived(info.columns.map((column) => column.width).join(' '))

  // Another filter of a view has nothing to do with it, and what was selected elsewhere neither
  function outdated(event: Event, docs: number[]): Outdated | undefined {
    if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'rows'
    if (event.kind !== 'doc-changed' || event.project !== api.id) return undefined
    if (!event.docs.some((doc) => docs.includes(doc))) return undefined
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }

  function cell(row: ListRow, { cell }: Column): string {
    const text = row.cells[cell] ?? ''
    return (cell === info.field && community && row.cells[cell + 1]) || text
  }

  async function showField(row: ListRow, name: string) {
    const place = await api.call('param/find/go', { finder, run: state.run, hit: row.id })
    if (place) await api.call('param/view/search', { view: place.view, rows: null, fields: onlyField(name) })
  }

  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row) return []
    const copy = (text: string, key: string): MenuItem => ({
      label: t(key),
      onselect: () => void platform.writeClipboard(text).catch(report),
    })
    const name = info.field === undefined ? '' : (row.cells[info.field] ?? '')
    return [
      ...(info.columns.some((column) => column.cell === 2)
        ? [
            copy(row.cells[1] ?? '', 'PARAM_FieldValueFinder_Context_Action_Copy_Row_ID'),
            copy(row.cells[2] ?? '', 'PARAM_FieldValueFinder_Context_Action_Copy_Row_Name'),
          ]
        : []),
      ...(name
        ? [
            {
              label: t('PARAM_Find_Show_Field'),
              tip: t('PARAM_Find_Show_Field_TT'),
              onselect: () => void afterSelecting(() => showField(row, name)).catch(report),
            },
          ]
        : []),
    ]
  }
</script>

{#snippet result(row: ListRow)}
  <span class="line" style:grid-template-columns={columns}>
    {#each info.columns as column (column.cell)}
      <Alias
        text={cell(row, column)}
        mode="cut"
        color={column.cell === info.field ? '--ImGui_AliasName_Text' : '--kit-text'}
      />
    {/each}
  </span>
{/snippet}

<Section
  title={t('PARAM_DataFinder_Header_Search_Results')}
  tip={t('PARAM_DataFinder_Header_Search_Results_TT')}
  fill={state.total > 0}
>
  <p>{t('PARAM_DataFinder_Search_Term')} <span class="term kit-selectable">{termOf(state.search)}</span></p>
  {#if state.unknown.length}
    <p class="warning">{t('PARAM_Find_Unknown_Targets', state.unknown.join(', '))}</p>
  {/if}
  <p role="status">
    {state.total
      ? t('PARAM_Find_Result_Count', state.total, state.params)
      : `${t('PARAM_DataFinder_No_Results')} ${t('PARAM_Find_Params_Searched', state.params)}`}
  </p>
  {#if state.listed < state.total}<p class="warning">{t('PARAM_Find_Results_Cut', state.listed)}</p>{/if}
  {#if state.gone}<p class="warning">{t('PARAM_Find_Results_Gone', state.gone)}</p>{/if}
  {#if state.total}
    <div class="line header" style:grid-template-columns={columns}>
      {#each info.columns as column (column.cell)}<span class="kit-cut">{t(column.title)}</span>{/each}
    </div>
    <div class="list">
      <VirtualList
        source="param/find"
        args={{ finder, run: state.run }}
        label={t('PARAM_DataFinder_Header_Search_Results')}
        row={result}
        multiple={false}
        {outdated}
        {menu}
      />
    </div>
  {/if}
</Section>

<style>
  .term {
    color: var(--ImGui_AliasName_Text);
    white-space: pre-wrap;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .line {
    display: grid;
    flex: 1;
    gap: 0.4rem;
    min-width: 0;
  }

  .header {
    flex: none;
    overflow: hidden;
    padding: 0 0.4rem;
    color: var(--kit-muted);
  }

  .list {
    display: flex;
    flex: 1 0 14rem;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  /* The headings stay above their columns when there is a scrollbar */
  .header,
  .list :global(.kit-list) {
    scrollbar-gutter: stable;
  }
</style>
