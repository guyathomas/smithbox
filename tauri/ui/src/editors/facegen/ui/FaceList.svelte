<!-- The faces of a param, and what is done with them (`FaceListView.cs`). The rows are the Param Editor's, with its clipboard. -->
<script lang="ts">
  import { platform, resource, type ListRow } from '$lib/api'
  import {
    afterSelecting,
    EmptyState,
    ErrorPanel,
    IconButton,
    Menu,
    SearchField,
    Select,
    t,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineShortcuts, keyText } from '$lib/shell'
  import type { FaceUsageFilter } from '../../../bindings/ed-facegen/ui'
  import type { ClipboardInfo } from '../../../bindings/ed-param/edit_core'
  import DuplicateDialog from '../../param/ui_shell_lists/DuplicateDialog.svelte'
  import EditDialog from '../../param/ui_shell_lists/EditDialog.svelte'
  import PasteDialog from '../../param/ui_shell_lists/PasteDialog.svelte'
  import AssignDialog from './AssignDialog.svelte'
  import { listOutdated, outdatedFor, run, useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api, answer, state: kept } = faces
  const panel = $derived(faces.panel)
  const param = $derived(panel?.param ?? null)
  const face = $derived(panel?.face ?? null)

  const params = resource(() => api.call('facegen/params'), {
    outdated: (event) => event.kind === 'view-changed' && event.project === api.id && event.editor === 'param',
  })
  const usage = $derived<FaceUsageFilter>(panel?.isReferenced ? kept.usage : 'All')

  let search = $state({ text: '', exact: false })
  let list = $state<ReturnType<typeof VirtualList>>()
  let field = $state<ReturnType<typeof SearchField>>()
  let found = $state(0)
  const args = $derived(param === null ? undefined : { param, ...search, usage })

  const usages = [
    ['All', 'FACEGEN_List_Usage_All'],
    ['Used', 'FACEGEN_List_Usage_Used'],
    ['Unused', 'FACEGEN_List_Usage_Unused'],
  ] as const

  /** The selected rows when the command arrives. Only within `afterSelecting`. */
  const selected = async () => (await api.call('facegen/panel')).selected
  const onSelected = (act: () => Promise<unknown>) => run(afterSelecting(act))
  const ofRows = async () => ({ view: 0, rows: await selected() })

  async function copy() {
    const copied = await api.call('param/row/copy', await ofRows())
    if (copied?.text) await platform.writeClipboard(copied.text)
  }

  let clipboard = $state.raw<ClipboardInfo | null>(null)
  let pasting = $state(false)
  async function askPaste() {
    clipboard = await api.call('param/clipboard')
    pasting = true
  }
  const canGo = $derived(params.value?.faces.some(({ doc }) => doc === clipboard?.param) ?? false)

  let duplicating = $state(false)
  let edited = $state.raw<{ row: ListRow; rows: number[] }>()
  async function askEdit(row: ListRow) {
    const rows = await selected()
    edited = { row, rows: rows.includes(row.id) ? rows : [row.id] }
  }
  async function rename({ id, name }: { id?: string; name?: string }) {
    if (!edited) return
    const of = { view: 0, rows: edited.rows }
    if (id !== undefined) await api.call('param/row/set-id', { ...of, id })
    if (name !== undefined) await api.call('param/row/rename', { ...of, name })
  }

  const act = {
    add: () => onSelected(() => api.call('facegen/rows/new')),
    copy: () => onSelected(copy),
    paste: () => onSelected(askPaste),
    duplicate: () => onSelected(() => api.call('facegen/rows/duplicate')),
    remove: () => onSelected(async () => args && api.call('facegen/rows/delete', args)),
    revert: () => onSelected(async () => api.call('param/row/reset', await ofRows())),
    copyText: (text: 'Ids' | 'Names' | 'IdsAndNames') =>
      onSelected(async () => platform.writeClipboard(await api.call('facegen/rows/text', { text }))),
  }

  /** The ID of the face that characters are chosen for. */
  let assigned = $state<number>()
  const assignTip = $derived(t(panel?.isReferenced ? 'FACEGEN_Assign_Menu_TT' : 'FACEGEN_Assign_Menu_Other_Param_TT'))

  const withoutKey = (key: string) => t(key, '').split('\n\n')[0]!

  function rowMenu(row: ListRow | undefined): MenuItem[] {
    const paste: MenuItem = {
      label: `${t('PARAM_RowWindow_Context_Action_Paste')}...`,
      shortcut: keyText('Paste'),
      onselect: act.paste,
    }
    const add: MenuItem = {
      label: t('FACEGEN_List_New_Face'),
      tip: t('FACEGEN_List_New_Face_TT'),
      onselect: act.add,
    }
    if (!row?.cells.length || !panel) return [paste, add]
    const id = Number(row.cells[0])
    const count = row.selected ? panel.selected.length : 1
    const text = (what: Parameters<typeof act.copyText>[0], key: string): MenuItem => ({
      label: t(key),
      tip: t(`${key}_TT`),
      onselect: () => act.copyText(what),
    })
    return [
      { heading: t('PARAM_RowWindow_Context_Row_Selection_Count_TT', count) },
      {
        label: t('PARAM_RowWindow_Edit_Row'),
        tip: t('PARAM_RowWindow_Edit_Row_TT'),
        onselect: () => onSelected(() => askEdit(row)),
      },
      { label: t('PARAM_RowWindow_Context_Action_Copy'), shortcut: keyText('Copy'), onselect: act.copy },
      paste,
      { label: t('PARAM_RowWindow_Context_Action_Delete'), shortcut: keyText('Delete'), onselect: act.remove },
      add,
      '-',
      { label: t('PARAM_RowWindow_Context_Duplicate_Header'), shortcut: keyText('Duplicate'), onselect: act.duplicate },
      { label: t('PARAM_RowWindow_Duplicate_Options'), onselect: () => (duplicating = true) },
      {
        label: t('PARAM_RowWindow_Context_Action_Revert_to_Default'),
        tip: t('PARAM_RowWindow_Context_Action_Revert_to_Default_TT'),
        disabled: count === 1 && row.vanilla === 'Added',
        onselect: act.revert,
      },
      {
        label: t('PARAM_RowWindow_Context_Info_Header'),
        items: [
          text('Ids', 'PARAM_RowWindow_Context_Action_Copy_ID'),
          text('Names', 'PARAM_RowWindow_Context_Action_Copy_Name'),
          text('IdsAndNames', 'PARAM_RowWindow_Context_Action_Copy_ID_And_Name'),
        ],
      },
      '-',
      {
        label: t('FACEGEN_Assign_Menu'),
        tip: assignTip,
        disabled: !panel.isReferenced,
        onselect: () => (assigned = id),
      },
      {
        label: t('FACEGEN_Open_In_Param_Editor'),
        onselect: () => faces.openInParams(panel.paramName, id),
      },
    ]
  }

  const options = (): MenuItem[] => [
    { heading: t('FACEGEN_List_Usage') },
    ...usages.map(([value, key]): MenuItem => ({
      label: t(key),
      tip: t('FACEGEN_List_Usage_TT'),
      checked: usage === value,
      disabled: !panel?.isReferenced,
      onselect: () => (kept.usage = value),
    })),
  ]

  const context = 'facegen/faces'
  /** False when there are no rows, so that a key can be for something else. */
  const withRows = (act: () => void) => () => (param === null ? false : act())
  defineShortcuts([
    {
      id: 'SelectAll',
      context,
      run: withRows(() => onSelected(async () => args && api.call('facegen/rows/select-all', args))),
    },
    { id: 'Copy', context, run: withRows(act.copy) },
    { id: 'Paste', context, run: withRows(act.paste) },
    { id: 'Duplicate', context, run: withRows(act.duplicate) },
    { id: 'Delete', context, run: withRows(act.remove) },
  ])
</script>

{#snippet line(row: ListRow)}
  <span class="line">
    <VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark>
    <span class="kit-cut name">{row.cells[1]}</span>
    {#if row.cells[2]}<span class="count">{t('FACEGEN_List_User_Count', row.cells[2])}</span>{/if}
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && param === null}
  <EmptyState title={t('FACEGEN_List_No_Params')} />
{:else if panel}
  <div class="faces">
    {#if (params.value?.faces.length ?? 0) > 1}
      <Select
        value={String(param)}
        options={params.value!.faces.map(({ doc, name }) => ({ value: String(doc), label: name }))}
        label={t('FACEGEN_Shown_Param')}
        tip={t('FACEGEN_List_Param_TT')}
        onselect={(doc) => api.call('facegen/param', { doc: Number(doc) })}
      />
    {/if}
    <div class="top">
      <Menu icon="Cogs" label={t('FACEGEN_List_Usage')} items={options} />
      <div class="search">
        <SearchField
          bind:this={field}
          value={search.text}
          exact={search.exact}
          onfilter={(text, exact) => void (search = { text, exact })}
          onleave={() => list?.focus()}
          placeholder={t('FACEGEN_List_Filter_Hint')}
          label={t('FACEGEN_List_Filter_Hint')}
        />
      </div>
      <IconButton
        icon="Plus"
        label={t('FACEGEN_List_New_Face')}
        tip={t('FACEGEN_List_New_Face_TT')}
        onclick={act.add}
      />
      <IconButton
        icon="Clone"
        label={t('FACEGEN_List_Duplicate')}
        tip={withoutKey('FACEGEN_List_Duplicate_TT')}
        shortcut={keyText('Duplicate')}
        disabled={!panel.selected.length}
        onclick={act.duplicate}
      />
      <IconButton
        icon="Trash"
        label={t('FACEGEN_List_Delete')}
        tip={withoutKey('FACEGEN_List_Delete_TT')}
        shortcut={keyText('Delete')}
        disabled={!panel.selected.length}
        onclick={act.remove}
      />
      <IconButton
        icon="UserPlus"
        label={t('FACEGEN_Assign_Menu')}
        tip={assignTip}
        disabled={!panel.isReferenced || !face}
        onclick={() => (assigned = face?.id)}
      />
      <IconButton
        icon="ExternalLink"
        label={t('FACEGEN_Open_In_Param_Editor')}
        disabled={!face}
        onclick={() => face && faces.openInParams(panel.paramName, face.id)}
      />
    </div>
    <p class="found" role="status">
      {t('FACEGEN_List_Count', found, panel.total)}{usage === 'All'
        ? ''
        : ` - ${t(usages.find(([value]) => value === usage)![1])}`}
    </p>
    <div class="list">
      <VirtualList
        bind:this={list}
        bind:count={found}
        source="facegen/faces"
        {args}
        label={t('FACEGEN_Window_List')}
        row={line}
        active={face?.row}
        multiple
        outdated={listOutdated(api.id)}
        menu={rowMenu}
      >
        {#snippet empty()}
          <EmptyState title={t('FACEGEN_List_None_Found')} />
        {/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<EditDialog row={edited?.row} count={edited?.rows.length ?? 1} onclose={() => (edited = undefined)} onapply={rename} />
<PasteDialog
  bind:open={pasting}
  {clipboard}
  panel={panel && { param: panel.param, paramName: panel.paramName, selected: panel.selected.length }}
  paste={(place, select) => api.call('facegen/rows/paste', { place, select })}
  show={canGo ? (doc) => api.call('facegen/param', { doc }) : undefined}
/>
<DuplicateDialog bind:open={duplicating} duplicate={() => api.call('facegen/rows/duplicate')} />
<AssignDialog face={assigned} onclose={() => (assigned = undefined)} />

<style>
  .faces {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .faces > :global(:first-child:not(.top)) {
    margin: 0.3rem 0.3rem 0;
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

  .found {
    margin: 0;
    padding: 0 0.4rem 0.2rem;
    color: var(--kit-muted);
  }

  .list {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    height: 100%;
  }

  .name {
    flex: 1;
    color: var(--ImGui_AliasName_Text);
  }

  .count {
    color: var(--kit-muted);
  }
</style>
