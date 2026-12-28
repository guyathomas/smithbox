<!-- The groups of a table param, which are its rows with one ID. A click shows the rows of one in the list of rows. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { resource, useProject, type Event, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Button,
    EmptyState,
    ErrorPanel,
    IconButton,
    SearchField,
    t,
    TextField,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, keyText, report, useView } from '$lib/shell'
  import { listHeight, listOutdated, panelOutdated, settingsOf } from '../ui_shell_lists/shared'
  import DuplicateDialog from './DuplicateDialog.svelte'
  import GroupDialog, { type Values } from './GroupDialog.svelte'

  const api = useProject()
  const view = useView()
  const settings = settingsOf([
    'ParamEditor_Enable_Compact_Mode',
    'ParamEditor_Enable_Table_Borders',
    'ParamEditor_Display_Table_List',
    'ParamEditor_Table_List_Display_Group_Stats',
    'ParamEditor_Table_List_Search_Rows',
  ])
  const rowHeight = $derived(listHeight(settings.values.ParamEditor_Enable_Compact_Mode))
  const borders = $derived(settings.values.ParamEditor_Enable_Table_Borders !== false)

  // The names of the groups become a document with the first rename, so no list of documents is complete
  const isEdit = (event: Event) => event.kind === 'doc-changed' && event.project === api.id
  const ofPanel = panelOutdated(api.id, () => view.view)
  const ofList = listOutdated(api.id, () => view.view)
  const answer = resource(() => api.call('param/table/panel', { view: view.view }), {
    outdated: (event, value) => isEdit(event) || ofPanel(event, value),
  })
  const outdated = (event: Event) => ofList(event, event.kind === 'doc-changed' ? event.docs : [])
  const panel = $derived(answer.value)
  const param = $derived(panel?.param ?? null)

  let field = $state<ReturnType<typeof SearchField>>()
  let list = $state<ReturnType<typeof VirtualList>>()

  /** A search on its way to the panel. The list gets it at once, so that the next key is for what it finds. */
  let asked = $state.raw<{ text: string }>()
  async function search(text: string) {
    const mine = { text }
    asked = mine
    const done = () => asked === mine && (asked = undefined)
    try {
      await api.call('param/table/search', { view: view.view, text })
      // Another search can have come after it
      setTimeout(done, 1000)
    } catch (error) {
      done()
      throw error
    }
  }
  const searched = $derived(asked?.text ?? panel?.search ?? '')
  $effect(() => {
    if (asked?.text === panel?.search) asked = undefined
  })

  const run = (done: Promise<unknown>) => void done.catch(report)
  /** What a key does with the group that is chosen by then. The menu names its own. */
  const onChosen = (act: (group: number) => Promise<unknown>) =>
    run(
      afterSelecting(async () => {
        const { group } = await api.call('param/table/panel', { view: view.view })
        if (group !== null) await act(group)
      }),
    )
  const duplicate = (group: number) => api.call('param/table/duplicate', { view: view.view, group })
  const remove = (group: number) => api.call('param/table/delete', { view: view.view, group })

  // A dialog is for the group it was opened for, whatever is chosen by the time of Apply
  let edited = $state.raw<{ row: number; values: Values }>()
  async function edit({ id, name }: Values) {
    if (!edited) return
    const { row: group, values } = edited
    if (id !== values.id) await api.call('param/table/set-id', { view: view.view, group, id })
    if (name !== undefined && name !== values.name) await api.call('param/table/rename', { group, name })
  }

  const check = (id: string, group: number | null) =>
    param === null ? Promise.resolve(null) : api.call('param/table/check-id', { param, id, group })

  let added = $state.raw<Values>()
  async function askNew(param: number, after: number | null) {
    added = { id: await api.call('param/table/free-id', { param, after }) }
  }

  let duplicated = $state<number>()
  let duplicating = $state(false)

  function menu(row: ListRow | undefined): MenuItem[] {
    if (param === null) return []
    const add: MenuItem = {
      label: t('PARAM_TableWindow_New_Group'),
      tip: t('PARAM_TableWindow_New_Group_Action_Create_TT'),
      onselect: () => run(askNew(param, row?.id ?? null)),
    }
    if (!row) return [add]
    const [id = '', name = ''] = row.cells
    return [
      {
        label: t('PARAM_TableWindow_Edit'),
        tip: t('PARAM_TableWindow_Edit_TT'),
        onselect: () => (edited = { row: row.id, values: { id, name } }),
      },
      add,
      '-',
      {
        label: t('PARAM_TableWindow_Context_Duplicate_Header'),
        tip: t('PARAM_TableWindow_Duplicate_Action_Apply_TT'),
        shortcut: keyText('Duplicate'),
        onselect: () => run(duplicate(row.id)),
      },
      {
        label: t('PARAM_TableWindow_Duplicate_Options'),
        onselect: () => ([duplicated, duplicating] = [row.id, true]),
      },
      '-',
      {
        label: t('PARAM_TableWindow_Context_Action_Delete'),
        tip: t('PARAM_TableWindow_Context_Action_Delete_TT'),
        shortcut: keyText('Delete'),
        onselect: () => run(remove(row.id)),
      },
    ]
  }

  // Alt+click on a name edits it in the list
  let renamed = $state<number>()
  let input = $state<ReturnType<typeof TextField>>()

  async function editInline(event: MouseEvent, row: ListRow) {
    if (!event.altKey) return
    renamed = row.id
    await tick()
    input?.focus()
  }

  const hasStats = $derived(settings.values.ParamEditor_Table_List_Display_Group_Stats ?? false)
  const hasWeights = $derived(hasStats && panel?.hasWeights === true)
  const searchesRows = $derived(settings.values.ParamEditor_Table_List_Search_Rows ?? false)
  const mode = (key: string, isOn: boolean, on: string, off: string) => t(`${key}_Hint`, t(`${key}_${isOn ? on : off}`))

  /** False when there are no groups, so that a key can be for something else. */
  const withGroups = (act: () => void) => () => (panel?.state === 'Shown' ? act() : false)
  defineShortcuts([
    { id: 'ParamEditor_Focus_Searchbar', context: 'param/tables', run: () => (field ? field.focus() : false) },
    { id: 'Duplicate', context: 'param/tables', run: withGroups(() => onChosen(duplicate)) },
    { id: 'Delete', context: 'param/tables', run: withGroups(() => onChosen(remove)) },
  ])
</script>

{#snippet line(row: ListRow)}
  {const [id, name, placeholder, count, weight] = $derived(row.cells)}
  <span class={['line', hasStats && 'stats', hasWeights && 'weights']}>
    <span class="kit-cut"><VanillaMark status={row.vanilla}>{id}</VanillaMark></span>
    {#if renamed === row.id}
      <span class="inline" onfocusout={() => (renamed = undefined)}>
        <!-- Begins with the name that is shown, to be changed instead of typed anew -->
        <TextField
          bind:this={input}
          value={name || placeholder || ''}
          oncommit={(name) => api.call('param/table/rename', { group: row.id, name })}
          label={t('PARAM_TableWindow_Col_Name')}
        />
      </span>
    {:else}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <span class="kit-cut" onclick={(event) => void editInline(event, row)}>
        {#if name || !placeholder}
          <VanillaMark status={row.vanilla}>{name || '\u00a0'}</VanillaMark>
        {:else}
          <span class="muted" {@attach tooltip(t('PARAM_TableWindow_Placeholder_Name_TT'))}>{placeholder}</span>
        {/if}
      </span>
    {/if}
    {#if hasStats}<span class="number muted">{count}</span>{/if}
    {#if hasWeights}
      {#if weight === '0'}
        <span class="number zero" {@attach tooltip(t('PARAM_TableWindow_Col_Weight_Zero_TT'))}>{weight}</span>
      {:else}
        <span class="number muted">{weight}</span>
      {/if}
    {/if}
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && param === null}
  <EmptyState title={t('PARAM_TableWindow_No_Param_Hint')} />
{:else if panel?.state === 'None'}
  <EmptyState title={t('PARAM_TableWindow_Not_Table_Hint', panel.paramName)} />
{:else if panel?.state === 'Hidden'}
  <EmptyState title={t('PARAM_TableWindow_Hidden_Hint')}>
    <Button
      tip={t('PARAM_ParamWindow_Display_Table_View_TT')}
      onclick={() => settings.set({ ParamEditor_Display_Table_List: true })}
    >
      {t('PARAM_ParamWindow_Display_Table_View')}
    </Button>
  </EmptyState>
{:else if panel}
  {const error = $derived(
    panel.searchError === null ? undefined : `${t('PARAM_SE_Error_Search_Header')} ${panel.searchError}`,
  )}
  <div class={['tables', { borders }]} style:--kit-control="{rowHeight}rem">
    <div class="top">
      <div class="search">
        <SearchField
          bind:this={field}
          value={panel.search}
          onfilter={search}
          onleave={() => list?.focus()}
          {error}
          label={t('PARAM_TableWindow_Search_Label')}
          placeholder={t(searchesRows ? 'PARAM_TableWindow_Search_Rows_Hint' : 'PARAM_TableWindow_Search_Hint')}
          tip={error ?? t('PARAM_RowWindow_Search_TT', keyText('ParamEditor_Focus_Searchbar'))}
        />
      </div>
      <IconButton
        icon="Filter"
        label={t('PARAM_TableWindow_ToggleSearchRows_Rows')}
        tip={mode('PARAM_TableWindow_ToggleSearchRows', searchesRows, 'Rows', 'Groups')}
        pressed={searchesRows}
        onclick={() => settings.set({ ParamEditor_Table_List_Search_Rows: !searchesRows })}
      />
      <IconButton
        icon="Calculator"
        label={t('PARAM_TableWindow_Stats')}
        tip={mode('PARAM_TableWindow_ToggleGroupStats', hasStats, 'Visible', 'Hidden')}
        pressed={hasStats}
        onclick={() => settings.set({ ParamEditor_Table_List_Display_Group_Stats: !hasStats })}
      />
      <IconButton
        icon="Table"
        label={t('PARAM_ParamWindow_Display_Table_View')}
        tip={t('PARAM_ParamWindow_Display_Table_View_TT')}
        pressed
        onclick={() => settings.set({ ParamEditor_Display_Table_List: false })}
      />
      <IconButton
        icon="PlusSquare"
        label={t('PARAM_TableWindow_Context_New_Group_Header')}
        tip={t('PARAM_TableWindow_New_Group_Action_Create_TT')}
        onclick={() => param !== null && run(askNew(param, panel.group))}
      />
    </div>
    <div class={['line', 'header', hasStats && 'stats', hasWeights && 'weights']}>
      <span>{t('PARAM_TableWindow_Col_ID')}</span>
      <span class="name">
        <span class="kit-cut" {@attach tooltip(t('PARAM_TableWindow_Table_List_TT'))}>
          {t('PARAM_TableWindow_Col_Name')}
        </span>
        <span class="count" role="status">
          {t('PARAM_TableWindow_Search_Match_Count', panel.found, panel.total)}
        </span>
      </span>
      {#if hasStats}
        <span class="number" {@attach tooltip(t('PARAM_TableWindow_Col_Rows_TT'))}>
          {t('PARAM_TableWindow_Col_Rows')}
        </span>
      {/if}
      {#if hasWeights}
        <span class="number" {@attach tooltip(t('PARAM_TableWindow_Col_Weight_TT'))}>
          {t('PARAM_TableWindow_Col_Weight')}
        </span>
      {/if}
    </div>
    <div class="list">
      <VirtualList
        bind:this={list}
        source="param/tables"
        args={{ view: view.view, param, search: searched }}
        label={t('PARAM_TableWindow_Table_List')}
        row={line}
        multiple={false}
        active={panel.group ?? undefined}
        {rowHeight}
        {outdated}
        {menu}
      >
        {#snippet empty()}
          <EmptyState title={t(searched ? 'PARAM_TableWindow_No_Match' : 'PARAM_TableWindow_No_Groups')} />
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<GroupDialog
  title={t('PARAM_TableWindow_Edit_Title', edited?.values.id ?? '')}
  values={edited?.values}
  check={(id) => check(id, edited?.row ?? null)}
  onclose={() => (edited = undefined)}
  onapply={edit}
/>
<GroupDialog
  title={t('PARAM_TableWindow_Context_New_Group_Header')}
  apply={t('PARAM_TableWindow_New_Group_Action_Create')}
  values={added}
  check={(id) => check(id, null)}
  onclose={() => (added = undefined)}
  onapply={({ id }) => api.call('param/table/add', { view: view.view, id })}
/>
<DuplicateDialog
  bind:open={duplicating}
  duplicate={async () => duplicated !== undefined && (await duplicate(duplicated))}
/>

<style>
  .tables {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .borders .line:not(.header) {
    box-shadow: inset 0 -1px var(--kit-line);
  }

  .borders .line > * + * {
    border-inline-start: 1px solid var(--kit-line);
    padding-inline-start: 0.35rem;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .line {
    display: grid;
    grid-template-columns: clamp(3.5rem, 30%, 6.5rem) minmax(0, 1fr);
    align-items: center;
    gap: 0.4rem;
    flex: 1;
    min-width: 0;
    height: 100%;
  }

  .stats {
    grid-template-columns: clamp(3.5rem, 25%, 6.5rem) minmax(0, 1fr) 3rem;
  }

  .weights {
    grid-template-columns: clamp(3.5rem, 20%, 6.5rem) minmax(0, 1fr) 3rem 3.5rem;
  }

  .header {
    flex: none;
    height: auto;
    padding: 0.1rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  .name {
    display: flex;
    overflow: hidden;
    justify-content: space-between;
    gap: 0.4rem;
    min-width: 0;
  }

  .count {
    white-space: nowrap;
  }

  .number {
    overflow: hidden;
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .muted {
    color: var(--kit-muted);
  }

  .zero {
    color: var(--ImGui_Warning_Text_Color);
  }

  .inline {
    display: flex;
    min-width: 0;
  }

  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
</style>
