<!-- The rows of the param that this view shows, and everything that is done with them. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { onEvent, platform, resource, useProject, type ListRow } from '$lib/api'
  import {
    confirm,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    Menu,
    SearchField,
    t,
    TextField,
    VanillaMark,
    VirtualList,
    type DropWhere,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText, openPanel, report, useView } from '$lib/shell'
  import type { ClipboardInfo } from '../../../bindings/ed-param/edit_core'
  import DuplicateDialog from './DuplicateDialog.svelte'
  import EditDialog from './EditDialog.svelte'
  import FindDialog from './FindDialog.svelte'
  import { rowCog, rowMenu, rowMenubar, rowSettings, type Filter, type RowActions } from './menus'
  import PasteDialog from './PasteDialog.svelte'
  import { history, listOutdated, panelOutdated, pinnedShown, rowHeight, settingsOf } from './shared'

  const api = useProject()
  const view = useView()
  const settings = settingsOf(rowSettings)

  const answer = resource(() => api.call('param/rows/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const panel = $derived(answer.value)
  const param = $derived(panel?.param ?? null)
  const outdated = listOutdated(api.id, () => view.view)

  // They change only with the param
  const answered = resource(
    () => (param === null ? Promise.resolve(undefined) : api.call('param/row/duplicate-options', { view: view.view })),
    { outdated: () => false },
  )
  const targets = $derived(answered.value?.targets ?? [])

  $effect(() => view.describe(panel?.stay ?? panel?.paramName ?? ''))

  let field = $state<ReturnType<typeof SearchField>>()
  let list = $state<ReturnType<typeof VirtualList>>()

  const search = (text: string) => api.call('param/view/search', { view: view.view, rows: text, fields: null })
  const filter: Filter = {
    is: (text) => panel?.search === text,
    toggle: (text) => void search(panel?.search === text ? '' : text).catch(report),
  }

  /** The selected rows of this view. */
  const selected = () => ({ view: view.view, rows: null })

  async function copy() {
    const copied = await api.call('param/row/copy', selected())
    if (copied?.text) await platform.writeClipboard(copied.text)
  }

  let clipboard = $state.raw<ClipboardInfo | null>(null)
  let pasting = $state(false)
  async function askPaste() {
    clipboard = await api.call('param/clipboard')
    pasting = true
  }

  let duplicating = $state(false)
  let finding = $state(false)
  let edited = $state.raw<{ row: ListRow; count: number }>()

  async function rename({ id, name }: { id?: string; name?: string }) {
    if (id !== undefined) await api.call('param/row/set-id', { ...selected(), id })
    if (name !== undefined) await api.call('param/row/rename', { ...selected(), name })
  }

  async function copyText(text: 'Ids' | 'Names' | 'IdsAndNames') {
    await platform.writeClipboard(await api.call('param/rows/text', { view: view.view, text }))
  }

  const jump = () => {
    if (panel?.active) void list?.reveal(panel.active.row).catch(report)
  }

  const run = (done: Promise<unknown>) => void done.catch(report)
  const actions: RowActions = {
    add: () => run(api.call('param/row/add', { view: view.view, id: null })),
    edit: (row) => (edited = { row, count: row.selected ? (panel?.selected ?? 1) : 1 }),
    copy: () => run(copy()),
    paste: () => run(askPaste()),
    remove: () => run(api.call('param/row/delete', selected())),
    duplicate: () => run(api.call('param/row/duplicate', selected())),
    duplicateWith: () => (duplicating = true),
    duplicateTo: (target) => run(api.call('param/row/duplicate-to', { ...selected(), target })),
    revert: () => run(api.call('param/row/reset', selected())),
    pin: (change) => run(api.call('param/rows/pin', { view: view.view, change })),
    compare: (row) => run(api.call('param/view/compare', { view: view.view, row, field: null })),
    copyText: (text) => run(copyText(text)),
    jump,
  }

  async function undoAll() {
    const { undo } = await api.call('edit/steps', history)
    const oldest = undo.at(-1)
    if (!oldest) return
    const title = t('EDITOR_Menubar_Action_Undo_All')
    if (await confirm({ title, text: t('PARAM_Undo_All_Dialog_Prompt', undo.length), accept: title, danger: true })) {
      await api.call('edit/undo-to', { ...history, step: oldest.id })
    }
  }

  // Alt+click on an ID or a name edits it in the list
  let inline = $state.raw<{ row: number; column: 0 | 1 }>()
  let input = $state<ReturnType<typeof TextField>>()
  let isSending = false

  async function editInline(event: MouseEvent, row: ListRow, column: 0 | 1) {
    if (!event.altKey) return
    inline = { row: row.id, column }
    await tick()
    input?.focus()
  }

  function endInline(focusList: boolean) {
    if (isSending || !inline) return
    inline = undefined
    if (focusList) list?.focus()
  }

  async function sendInline(row: number, column: 0 | 1, text: string) {
    isSending = true
    const rows = { view: view.view, rows: [row] }
    try {
      if (column === 0) await api.call('param/row/set-id', { ...rows, id: text })
      else await api.call('param/row/rename', { ...rows, name: text })
      isSending = false
      if (inline?.row === row) endInline(document.activeElement?.closest('.inline') !== null)
    } finally {
      isSending = false
    }
  }

  interface Dragged {
    param: number
    /** Null for the selected ones. */
    rows: number[] | null
  }
  const isDragged = (data: unknown): data is Dragged => typeof data === 'object' && !!data && 'param' in data
  const drag = (row: ListRow) =>
    param === null
      ? undefined
      : {
          data: { param, rows: row.selected ? null : [row.id] } satisfies Dragged,
          label: t('PARAM_RowWindow_Row_Drag_TT', row.cells[0]),
        }
  const over = (data: unknown, row: ListRow | undefined, where: DropWhere) =>
    isDragged(data) && data.param === param && !!row && where !== 'into'
  function drop(data: unknown, row: ListRow | undefined, where: DropWhere) {
    if (!isDragged(data) || !row) return
    run(api.call('param/row/move', { view: view.view, rows: data.rows, target: row.id, after: where === 'after' }))
  }

  const menu = (row: ListRow | undefined) => (panel ? rowMenu(row, panel, settings.values, targets, actions) : [])

  const pinsApart = $derived(settings.values.ParamEditor_Row_List_Pinned_Stay_Visible !== false)
  const hasBackground = $derived(settings.values.ParamEditor_Row_List_Display_Modified_Row_Bg ?? false)
  const isComparing = $derived(panel?.compareField != null)

  $effect(() =>
    onEvent('navigate', (event) => {
      const isMine = event.project === api.id && view.current && event.command === 'param/menu/ctrlVPopup'
      if (isMine) actions.paste()
    }),
  )

  const lists = ['param/params', 'param/rows', 'param/fields']
  /** False when there are no rows, so that a key can be for something else. */
  const withRows = (act: () => void) => () => (param === null ? false : act())
  const step = (down: boolean) =>
    withRows(() => {
      if (!inline) run(api.call('param/rows/step', { view: view.view, down }))
    })
  defineShortcuts([
    { id: 'ParamEditor_Focus_Searchbar', context: 'param/rows', run: () => (field ? field.focus() : false) },
    {
      id: 'SelectAll',
      context: lists,
      run: withRows(() => run(api.call('param/rows/select-all', { view: view.view }))),
    },
    { id: 'Copy', context: lists, run: withRows(actions.copy) },
    { id: 'Paste', context: lists, run: withRows(actions.paste) },
    { id: 'Duplicate', context: lists, run: withRows(actions.duplicate) },
    { id: 'Delete', context: lists, run: withRows(actions.remove) },
    { id: 'Jump', context: lists, run: withRows(actions.jump) },
    { id: 'Find', context: 'param', run: withRows(() => void (finding = !isDialogOpen())) },
    { id: 'Reorder_Up', context: 'param/rows', repeat: true, run: step(false) },
    { id: 'Reorder_Down', context: 'param/rows', repeat: true, run: step(true) },
    {
      id: 'ParamEditor_RowList_Sort_Rows',
      context: 'param',
      run: withRows(() => run(api.call('param/row/sort', { view: view.view }))),
    },
  ])

  const saving = (key: 'ParamEditor_Allow_Unmodified_Save' | 'ParamEditor_Allow_Automatic_Save', text: string) => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings.values[key] ?? false,
    onselect: () => settings.set({ [key]: !settings.values[key] }),
  })
  defineMenus({
    editor: 'param',
    file: () => [
      saving('ParamEditor_Allow_Unmodified_Save', 'EDITOR_Menubar_Allow_Unmodified_Save'),
      saving('ParamEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
    ],
    edit: () => [
      { label: `${t('EDITOR_Menubar_Action_Undo_All')}...`, onselect: () => run(undoAll()) },
      { label: t('PARAM_EditHistory_Menu'), onselect: () => void openPanel('param/history', { focus: true }) },
      '-',
      rowMenubar(panel, targets, actions),
      {
        label: t('PARAM_RowSort_Sort_Rows'),
        tip: t('PARAM_RowSort_Sort_Rows_Hint'),
        shortcut: keyText('ParamEditor_RowList_Sort_Rows'),
        disabled: param === null,
        onselect: () => run(api.call('param/row/sort', { view: view.view })),
      },
    ],
  })
</script>

{#snippet cell(row: ListRow, column: 0 | 1)}
  {#if inline?.row === row.id && inline.column === column}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span
      class="inline"
      onfocusout={() => endInline(false)}
      onkeydown={(event) => {
        if (event.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return
        event.stopPropagation()
        endInline(true)
      }}
    >
      <TextField
        bind:this={input}
        value={row.cells[column] ?? ''}
        oncommit={(text) => sendInline(row.id, column, text)}
        label={t(column === 0 ? 'PARAM_RowWindow_Col_ID' : 'PARAM_RowWindow_Col_Name')}
      />
    </span>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <span class="kit-cut" onclick={(event) => void editInline(event, row, column)}>
      <VanillaMark status={row.vanilla} enabled={!hasBackground}>{row.cells[column] || '\u00a0'}</VanillaMark>
    </span>
  {/if}
{/snippet}

{#snippet line(row: ListRow)}
  <span class={['line', isComparing && 'comparing', hasBackground && 'marked']} data-status={row.vanilla}>
    {@render cell(row, 0)}
    {@render cell(row, 1)}
    {#if isComparing}<span class="kit-cut">{row.cells[2]}</span>{/if}
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel?.stay}
  <EmptyState title={t('PARAM_RowWindow_Stay_Hint', panel.stay)} />
{:else if panel && param === null}
  <EmptyState title={t('PARAM_RowWindow_Hint')} />
{:else if panel}
  {const error = $derived(
    panel.searchError === null ? undefined : `${t('PARAM_SE_Error_Search_Header')} ${panel.searchError}`,
  )}
  <div class="rows">
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('PARAM_RowWindow_Options')}
        items={() => rowCog(settings.values, settings.set, filter)}
      />
      <div class="search">
        <SearchField
          bind:this={field}
          value={panel.search}
          onfilter={search}
          onleave={() => list?.focus()}
          {error}
          label={t('PARAM_RowWindow_Search_Label')}
          placeholder={t('PARAM_RowWindow_Search_Hint')}
          tip={error ?? t('PARAM_RowWindow_Search_TT', keyText('ParamEditor_Focus_Searchbar'))}
        />
      </div>
      <IconButton
        icon="AngleDoubleLeft"
        label={t('PARAM_RowWindow_CogMenu_GoTo_Action')}
        tip={t('PARAM_RowWindow_CogMenu_GoTo_Action_TT')}
        shortcut={keyText('Jump')}
        disabled={!panel.active}
        onclick={jump}
      />
      <IconButton
        icon="Filter"
        label={t('PARAM_RowWindow_CogMenu_Filter_Modified_Action')}
        tip={t('PARAM_RowWindow_CogMenu_Filter_Modified_Action_TT')}
        pressed={filter.is('modified')}
        onclick={() => filter.toggle('modified')}
      />
      <IconButton
        icon="Plus"
        label={t('PARAM_RowWindow_CogMenu_Filter_Added_Action')}
        tip={t('PARAM_RowWindow_CogMenu_Filter_Added_Action_TT')}
        pressed={filter.is('added')}
        onclick={() => filter.toggle('added')}
      />
      <IconButton
        icon="PlusSquare"
        label={t('PARAM_RowWindow_Add_Row')}
        tip={t('PARAM_RowWindow_Add_Row_TT')}
        onclick={actions.add}
      />
    </div>
    <div class={['line', 'header', isComparing && 'comparing']}>
      <span>{t('PARAM_RowWindow_Col_ID')}</span>
      <span class="name">
        <span class="kit-cut">{t('PARAM_RowWindow_Col_Name')}</span>
        <span class="count" role="status">
          {t('PARAM_RowWindow_Search_Match_Count', panel.found, panel.total)}
        </span>
      </span>
      {#if isComparing}<span class="kit-cut">{panel.compareField}</span>{/if}
    </div>
    {#if pinsApart && panel.pins.length}
      <div class="pins" style:height="calc({Math.min(panel.pins.length, pinnedShown) * rowHeight}rem + 2px)">
        <VirtualList
          source="param/rows"
          args={{ view: view.view, param, pinned: true, pins: panel.pins }}
          label={t('PARAM_RowWindow_Pinned')}
          row={line}
          {rowHeight}
          {outdated}
          {menu}
        />
      </div>
    {/if}
    <div class="list">
      <VirtualList
        bind:this={list}
        source="param/rows"
        args={{ view: view.view, param, search: panel.search, pins: pinsApart ? [] : panel.pins }}
        label={t('PARAM_Window_Rows')}
        row={line}
        active={panel.active?.row}
        {rowHeight}
        {outdated}
        {menu}
        {drag}
        {over}
        ondrop={drop}
      >
        {#snippet empty()}
          <EmptyState title={t(panel.total ? 'PARAM_RowWindow_No_Match' : 'PARAM_RowWindow_No_Rows')} />
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<EditDialog row={edited?.row} count={edited?.count ?? 1} onclose={() => (edited = undefined)} onapply={rename} />
<PasteDialog
  bind:open={pasting}
  {clipboard}
  {panel}
  paste={(place, select) => api.call('param/row/paste', { view: view.view, place, select })}
  show={(param) => api.call('param/view/select-param', { view: view.view, param })}
/>
<DuplicateDialog
  bind:open={duplicating}
  options={answered.value}
  duplicate={() => api.call('param/row/duplicate', selected())}
/>
<FindDialog
  bind:open={finding}
  find={async (id) => (await api.call('param/rows/select-id', { view: view.view, id })) !== null}
/>

<style>
  .rows {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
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

  .comparing {
    grid-template-columns: clamp(3.5rem, 30%, 6.5rem) minmax(0, 1fr) clamp(3rem, 25%, 8rem);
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

  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .count {
    white-space: nowrap;
  }

  .marked[data-status='Modified'] {
    background: color-mix(in srgb, var(--ImGui_Vanilla_Modified_Text) 25%, transparent);
  }

  .marked[data-status='Added'] {
    background: color-mix(in srgb, var(--ImGui_Vanilla_Added_Text) 25%, transparent);
  }

  .inline {
    display: flex;
    min-width: 0;
  }

  .pins,
  .list {
    display: flex;
    flex-direction: column;
  }

  .pins {
    flex: none;
    border-bottom: 1px solid var(--kit-line);
  }

  .list {
    flex: 1;
    min-height: 0;
  }
</style>
