<!-- The rows of the param that this view shows, and everything that is done with them. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { ApiError, onEvent, platform, resource, useProject, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    Button,
    confirm,
    EmptyState,
    ErrorPanel,
    IconButton,
    isDialogOpen,
    look,
    Menu,
    SearchField,
    t,
    TextField,
    tooltip,
    VirtualList,
    type DropWhere,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, keyText, navigate, openPanel, report, useView } from '$lib/shell'
  import type { ClipboardInfo } from '../../../bindings/ed-param/edit_core'
  import Marked from '../finders_compare/Marked.svelte'
  import { rowMarks } from '../finders_compare/marks.svelte'
  import UsedBy from '../references/UsedBy.svelte'
  import Autofill from '../ui_mass_edit/Autofill.svelte'
  import { massEditRows } from '../ui_mass_edit/popup'
  import DuplicateDialog from './DuplicateDialog.svelte'
  import EditDialog from './EditDialog.svelte'
  import FindDialog from './FindDialog.svelte'
  import { gameText, rowCog, rowMenu, rowMenubar, rowSettings, type Filter, type RowActions } from './menus'
  import PasteDialog from './PasteDialog.svelte'
  import { history, listHeight, listOutdated, panelOutdated, pinnedShown, settingsOf } from './shared'

  const api = useProject()
  const view = useView()
  const settings = settingsOf(rowSettings)
  const rowHeight = $derived(listHeight(settings.values.ParamEditor_Enable_Compact_Mode))
  const wrap = $derived(settings.values.ParamEditor_Row_List_Enable_Line_Wrapping !== false)
  const borders = $derived(settings.values.ParamEditor_Enable_Table_Borders !== false)

  const answer = resource(() => api.call('param/rows/panel', { view: view.view }), {
    outdated: panelOutdated(api.id, () => view.view),
  })
  const panel = $derived(answer.value)
  const param = $derived(panel?.param ?? null)
  const marks = rowMarks(() => param)

  // They change only with the param
  const answered = resource(
    () => (param === null ? Promise.resolve(undefined) : api.call('param/row/duplicate-options', { view: view.view })),
    { outdated: () => false },
  )
  const targets = $derived(answered.value?.targets ?? [])

  $effect(() => view.describe(panel?.stay ?? panel?.paramName ?? ''))

  let field = $state<ReturnType<typeof SearchField>>()
  let list = $state<ReturnType<typeof VirtualList>>()

  /** A search on its way to the panel. The list gets it at once, so that the next key is for what it finds. */
  let asked = $state.raw<{ param: number | null; text: string }>()
  async function search(text: string) {
    if (param === null) return
    const mine = { param, text }
    asked = mine
    const done = () => asked === mine && (asked = undefined)
    try {
      await api.call('param/view/search', { view: view.view, param, rows: text, fields: null })
      // Another search can have come after it, as from a link
      setTimeout(done, 1000)
    } catch (error) {
      done()
      throw error
    }
  }
  const searched = $derived(asked?.param === param ? asked.text : (panel?.search ?? ''))
  const outdated = listOutdated(
    api.id,
    () => view.view,
    () => searched,
  )
  $effect(() => {
    if (asked?.text === panel?.search) asked = undefined
  })
  const filter: Filter = {
    is: (text) => panel?.search === text,
    toggle: (text) => void search(panel?.search === text ? '' : text).catch(report),
  }

  /** The rows this view has selected when the command arrives. Only within `afterSelecting`. */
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

  // A dialog is for the rows it was opened for, whatever is selected or shown by the time of Apply
  const chosen = () => api.call('param/rows/selected', { view: view.view })
  let duplicated = $state.raw<number[]>([])
  let duplicating = $state(false)
  async function askDuplicate() {
    duplicated = await chosen()
    duplicating = duplicated.length > 0
  }

  let finding = $state(false)
  let edited = $state.raw<{ row: ListRow; rows: number[] }>()
  async function askEdit(row: ListRow) {
    const rows = await chosen()
    edited = { row, rows: rows.includes(row.id) ? rows : [row.id] }
  }

  async function rename({ id, name }: { id?: string; name?: string }) {
    if (!edited) return
    const of = { view: view.view, rows: edited.rows }
    if (name !== undefined) await api.call('param/row/rename', { ...of, name, ...(id !== undefined && { id }) })
    else if (id !== undefined) await api.call('param/row/set-id', { ...of, id })
  }

  async function copyText(text: 'Ids' | 'Names' | 'IdsAndNames') {
    await platform.writeClipboard(await api.call('param/rows/text', { view: view.view, text }))
  }

  const jump = () => {
    if (panel?.active) void list?.reveal(panel.active.row).catch(report)
  }

  let used = $state.raw<{ param: string; id: number }>()

  async function goToText(row: number) {
    const link = await api.call('param/references/text-of-row', row)
    if (link !== null) await navigate(link, api.id)
  }

  const run = (done: Promise<unknown>) => void done.catch(report)
  const onSelected = (act: () => Promise<unknown>) => run(afterSelecting(act))
  const actions: RowActions = {
    add: () => onSelected(() => api.call('param/row/add', { view: view.view, id: null })),
    edit: (row) => onSelected(() => askEdit(row)),
    copy: () => onSelected(copy),
    paste: () => onSelected(askPaste),
    remove: () =>
      onSelected(() =>
        // The row that is selected then is one of the same table group
        panel?.inGroups
          ? api.call('param/table/delete-rows', { view: view.view })
          : api.call('param/row/delete', selected()),
      ),
    duplicate: () => onSelected(() => api.call('param/row/duplicate', selected())),
    duplicateWith: () => onSelected(askDuplicate),
    duplicateTo: (target) => onSelected(() => api.call('param/row/duplicate-to', { ...selected(), target })),
    revert: () => onSelected(() => api.call('param/row/reset', selected())),
    pin: (change) => onSelected(() => api.call('param/rows/pin', { view: view.view, change })),
    compare: (row) => run(api.call('param/rows/compare', { view: view.view, row })),
    copyText: (text) => onSelected(() => copyText(text)),
    jump,
    usedBy: (row) => {
      if (panel?.paramName) used = { param: panel.paramName, id: Number(row.cells[0]) }
    },
    goToText: (row) => run(goToText(row)),
    massEdit: (how) => onSelected(async () => massEditRows(api, view.view, how)),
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
  let inline = $state.raw<{ row: number; column: 0 | 1; pinned: boolean }>()
  let input = $state<ReturnType<typeof TextField>>()
  let sending: typeof inline

  async function editInline(event: MouseEvent, row: ListRow, column: 0 | 1, pinned: boolean) {
    if (!event.altKey) return
    inline = { row: row.id, column, pinned }
    await tick()
    input?.focus()
  }

  function endInline(focusList: boolean) {
    if (!inline || inline === sending) return
    inline = undefined
    if (focusList) list?.focus()
  }

  async function sendInline(row: number, column: 0 | 1, text: string) {
    const mine = (sending = inline)
    const rows = { view: view.view, rows: [row] }
    try {
      if (column === 0) await api.call('param/row/set-id', { ...rows, id: text })
      else await api.call('param/row/rename', { ...rows, name: text })
      if (sending === mine) sending = undefined
      if (inline === mine) endInline(document.activeElement?.closest('.inline') !== null)
    } finally {
      if (sending === mine) sending = undefined
    }
  }

  // A null row list means the selection of this view. Another view can show the same param.
  const dragOwner = Symbol()
  interface Dragged {
    owner: symbol
    param: number
    /** Null for the selected ones. */
    rows: number[] | null
  }
  const isDragged = (data: unknown): data is Dragged => {
    const item = data as Partial<Dragged> | null
    return item?.owner === dragOwner && item.param === param
  }
  const drag = (row: ListRow) =>
    param === null
      ? undefined
      : {
          data: { owner: dragOwner, param, rows: row.selected ? null : [row.id] } satisfies Dragged,
          label: t('PARAM_RowWindow_Row_Drag_TT', row.cells[0]),
        }
  const over = (data: unknown, row: ListRow | undefined, where: DropWhere) =>
    isDragged(data) &&
    !!row &&
    where !== 'into' &&
    // At the top of this list they aren't in their place
    (pinsApart || !panel?.pins.includes(Number(row.cells[0])))
  function drop(data: unknown, row: ListRow | undefined, where: DropWhere) {
    if (!isDragged(data) || !row) return
    run(api.call('param/row/move', { view: view.view, rows: data.rows, target: row.id, after: where === 'after' }))
  }

  const textOf = (row: ListRow) => panel && gameText(row, panel)
  async function follow(row: number, command: string) {
    // A character's face or the row ID may have changed in another view while the menu was open.
    const choices = await api.call('param/rows/jumps', row)
    if (!choices.some((item) => item.command === command)) {
      throw new ApiError({ code: 'Conflict', message: t('PROPS_Gone'), details: null })
    }
    await navigate(command, api.id)
  }

  function menu(row: ListRow | undefined) {
    const current = panel
    if (!current) return []
    if (!row || !current.hasEditorLinks) return rowMenu(row, current, settings.values, targets, actions)
    return api.call('param/rows/jumps', row.id).then((links) => {
      if (!panel || panel.param !== current.param) return []
      const jumps = links.map(({ label, command }) => ({
        label: t(label),
        tip: t(`${label}_TT`),
        onselect: () => onSelected(() => follow(row.id, command)),
      }))
      return rowMenu(row, panel, settings.values, targets, actions, jumps)
    })
  }

  const pinsApart = $derived(
    !settings.values.Param_PinGroups_ShowOnlyPinnedRows &&
      settings.values.ParamEditor_Row_List_Pinned_Stay_Visible !== false,
  )
  const hasBackground = $derived(settings.values.ParamEditor_Row_List_Display_Modified_Row_Bg ?? false)
  const isComparing = $derived(panel?.compareField != null)
  const hasChances = $derived(panel?.hasChances ?? false)

  $effect(() =>
    onEvent('navigate', (event) => {
      const isMine = event.project === api.id && view.current && event.command === 'param/menu/ctrlVPopup'
      if (isMine) actions.paste()
    }),
  )

  const lists = ['param/params', 'param/rows', 'param/fields']
  // Duplicate and Delete are for the groups there
  const withTables = [...lists, 'param/tables']
  /** False when there are no rows, so that a key can be for something else. */
  const withRows = (act: () => void) => () => (param === null ? false : act())
  const step = (down: boolean) =>
    withRows(() => {
      if (!inline) onSelected(() => api.call('param/rows/step', { view: view.view, down }))
    })
  defineShortcuts([
    { id: 'ParamEditor_Focus_Searchbar', context: 'param/rows', run: () => (field ? field.focus() : false) },
    {
      id: 'SelectAll',
      context: withTables,
      run: withRows(() => run(api.call('param/rows/select-all', { view: view.view }))),
    },
    { id: 'Copy', context: withTables, run: withRows(actions.copy) },
    { id: 'Paste', context: withTables, run: withRows(actions.paste) },
    { id: 'Duplicate', context: lists, run: withRows(actions.duplicate) },
    { id: 'Delete', context: lists, run: withRows(actions.remove) },
    { id: 'Jump', context: withTables, run: withRows(actions.jump) },
    { id: 'Find', context: 'param', run: withRows(() => void (finding = !isDialogOpen())) },
    { id: 'Reorder_Up', context: 'param/rows', repeat: true, run: step(false) },
    { id: 'Reorder_Down', context: 'param/rows', repeat: true, run: step(true) },
    {
      id: 'ParamEditor_RowList_Sort_Rows',
      context: 'param',
      run: withRows(() => run(api.call('param/row/sort', { view: view.view }))),
    },
    {
      id: 'ParamEditor_RowList_Inherit_Referenced_Row_Name',
      context: 'param/rows',
      run: withRows(() => onSelected(() => api.call('param/references/inherit-name', { view: view.view }))),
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

{#snippet cell(row: ListRow, column: 0 | 1, pinned: boolean)}
  {#if inline?.row === row.id && inline.column === column && inline.pinned === pinned}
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
    <span
      class={wrap && column === 1 ? 'wrapped' : 'kit-cut'}
      onclick={(event) => void editInline(event, row, column, pinned)}
    >
      <Marked {marks} {row}>{row.cells[column] || '\u00a0'}</Marked>
      {#if column === 1 && textOf(row) !== undefined}<span class="text">&lt;{textOf(row)}&gt;</span>{/if}
    </span>
  {/if}
{/snippet}

{#snippet cells(row: ListRow, pinned: boolean)}
  <span
    class={['line', isComparing && 'comparing', hasChances && 'chances', hasBackground && 'marked']}
    data-status={look.Interface_Vanilla_Highlight ? row.vanilla : undefined}
    data-filtered={marks.of(row.id)?.filter}
  >
    {@render cell(row, 0, pinned)}
    {@render cell(row, 1, pinned)}
    {#if isComparing}<span class="kit-cut">{row.cells[2]}</span>{/if}
    {#if hasChances}
      {const [chance, about] = $derived(row.cells.slice(3))}
      <span class={['chance', chance === '0%' && 'never']} {@attach tooltip(about)}>{chance}</span>
    {/if}
  </span>
{/snippet}

<!-- A row can be in both lists -->
{#snippet line(row: ListRow)}{@render cells(row, false)}{/snippet}
{#snippet pinnedLine(row: ListRow)}{@render cells(row, true)}{/snippet}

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
  <div class={['rows', { borders }]} style:--kit-control="{rowHeight}rem">
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('PARAM_RowWindow_Options')}
        items={() => rowCog(settings.values, settings.set, filter)}
      />
      <div class="search">
        {#key param}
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
        {/key}
      </div>
      <Autofill {api} part="Rows" onfill={(text) => void search(text).catch(report)} />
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
    {#if panel.hiddenSelected > 0}
      <div class="selection">
        <span role="status">{t('PARAM_RowWindow_Hidden_Selection', panel.selected, panel.hiddenSelected)}</span>
        <Button onclick={() => onSelected(() => api.call('param/rows/keep-visible', { view: view.view }))}>
          {t('PARAM_RowWindow_Keep_Visible')}
        </Button>
      </div>
    {/if}
    <div class={['line', 'header', isComparing && 'comparing', hasChances && 'chances']}>
      <span>{t('PARAM_RowWindow_Col_ID')}</span>
      <span class="name">
        <span class="kit-cut">{t('PARAM_RowWindow_Col_Name')}</span>
        <span class="count" role="status">
          {t('PARAM_RowWindow_Search_Match_Count', panel.found, panel.total)}
        </span>
      </span>
      {#if isComparing}<span class="kit-cut">{panel.compareField}</span>{/if}
      {#if hasChances}
        <span class="chance-title" {@attach tooltip(t('PARAM_RowWindow_Col_Chance_TT'))}>
          {t('PARAM_RowWindow_Col_Chance')}
        </span>
      {/if}
    </div>
    {#if pinsApart && panel.pins.length}
      <div class="pins" style:height="calc({Math.min(panel.pins.length, pinnedShown) * rowHeight}rem + 2px)">
        <VirtualList
          source="param/rows"
          args={{ view: view.view, param, pinned: true, pins: panel.pins }}
          label={t('PARAM_RowWindow_Pinned')}
          row={pinnedLine}
          {rowHeight}
          {wrap}
          {outdated}
          {menu}
        />
      </div>
    {/if}
    <div class="list">
      <VirtualList
        bind:this={list}
        source="param/rows"
        args={{
          view: view.view,
          param,
          search: searched,
          pins: pinsApart ? [] : panel.pins,
          round: searched ? marks.round : 0,
          group: panel.group,
        }}
        label={t('PARAM_Window_Rows')}
        row={line}
        active={panel.active?.row}
        {rowHeight}
        {wrap}
        {outdated}
        {menu}
        {drag}
        {over}
        ondrop={drop}
      >
        {#snippet empty()}
          {#if panel.inGroups && panel.group === null && panel.total}
            <EmptyState title={t('PARAM_RowWindow_Select_Table_Group_Hint')} />
          {:else}
            <EmptyState title={t(panel.total ? 'PARAM_RowWindow_No_Match' : 'PARAM_RowWindow_No_Rows')} />
          {/if}
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

{#if used}<UsedBy {...used} onclose={() => (used = undefined)} />{/if}
<EditDialog row={edited?.row} count={edited?.rows.length ?? 1} onclose={() => (edited = undefined)} onapply={rename} />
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
  duplicate={() => api.call('param/row/duplicate', { view: view.view, rows: duplicated })}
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

  .wrapped {
    min-width: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .line:has(.wrapped) {
    min-height: var(--row);
    height: auto;
  }

  .borders .line:not(.header) {
    box-shadow: inset 0 -1px var(--kit-line);
  }

  .borders .line > * + * {
    border-inline-start: 1px solid var(--kit-line);
    padding-inline-start: 0.35rem;
  }

  .comparing {
    grid-template-columns: clamp(3.5rem, 30%, 6.5rem) minmax(0, 1fr) clamp(3rem, 25%, 8rem);
  }

  .chances {
    grid-template-columns: clamp(3.5rem, 30%, 6.5rem) minmax(0, 1fr) 4.5rem;
  }

  .comparing.chances {
    grid-template-columns: clamp(3.5rem, 30%, 6.5rem) minmax(0, 1fr) clamp(3rem, 25%, 8rem) 4.5rem;
  }

  .chance,
  .chance-title {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .chance {
    color: var(--ImGui_AliasName_Text);
  }

  .never {
    color: var(--kit-muted);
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

  .selection {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    padding: 0 0.3rem 0.3rem;
    color: var(--kit-warning);
  }

  .marked[data-status='Modified'],
  .marked[data-status='Added'] {
    background: var(--ParamRowDiffBackgroundColor);
  }

  .marked[data-filtered='true'] {
    background: var(--ParamRowModifiedFilterBackgroundColor);
  }

  .text {
    color: var(--ImGui_FmgRef_Text);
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
