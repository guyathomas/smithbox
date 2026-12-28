<script lang="ts">
  import { onEvent, platform, resource, type ListRow } from '$lib/api'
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
  import type { ClipboardInfo } from '../../../bindings/ed-param/edit_core'
  import type { Selection } from '../../../bindings/ed-projectile/ui'
  import DuplicateDialog from '../../param/ui_shell_lists/DuplicateDialog.svelte'
  import EditDialog from '../../param/ui_shell_lists/EditDialog.svelte'
  import PasteDialog from '../../param/ui_shell_lists/PasteDialog.svelte'
  import { l, listed, listOutdated, outdatedFor, run, useSimulation, type Pick } from './shared.svelte'

  const sim = useSimulation()
  const { api } = sim
  let pick = $state.raw<Pick>()
  let request = 0
  // A link to the same playing row also returns to its param. Retire a pending
  // dropdown choice even if the backend has no change of playback to announce.
  $effect(() =>
    onEvent('navigate', (event) => {
      if (event.project === api.id && event.command.startsWith('projectile/select/')) {
        request++
        pick = undefined
      }
    }),
  )
  $effect(() => {
    if (pick && pick.active !== sim.shown?.row?.row) pick = undefined
  })
  const params = resource(() => api.call('projectile/params'), {
    outdated: (event) => event.kind === 'view-changed' && event.project === api.id && event.editor === 'param',
  })
  const param = $derived(listed(params.value?.params ?? [], sim.shown?.row, pick))
  const doc = $derived(param?.doc)
  const selection = resource<Selection | undefined>(
    async () => (doc === undefined ? undefined : api.call('projectile/rows/selection', { param: doc })),
    { outdated: outdatedFor(api.id) },
  )
  const panel = $derived(selection.value?.docs[0] === doc ? selection.value : undefined)
  async function show(next: number) {
    if (doc === next) return
    const current = ++request
    const active = sim.shown?.row?.row
    await api.call('projectile/rows/list', { param: next })
    if (current === request && active === sim.shown?.row?.row) pick = { doc: next, active }
  }
  let search = $state({ text: '', exact: false })
  let list = $state<ReturnType<typeof VirtualList>>()
  let count = $state(0)
  const args = $derived(doc === undefined ? undefined : { param: doc, ...search })

  // Always obtain the selection after an in-flight menu click, not from the last page.
  const selected = async () => (doc === undefined ? undefined : api.call('projectile/rows/selection', { param: doc }))
  const ofRows = async () => ({ view: 0, rows: (await selected())?.rows ?? [] })
  const dispatch = (action: () => Promise<unknown>) => run(afterSelecting(action))
  async function copy() {
    const copied = await api.call('param/row/copy', await ofRows())
    if (copied?.text) await platform.writeClipboard(copied.text)
  }
  const duplicate = async () => api.call('param/row/duplicate', await ofRows())
  let duplicating = $state(false)
  let clipboard = $state.raw<ClipboardInfo | null>(null)
  let pasting = $state(false)
  async function askPaste() {
    clipboard = await api.call('param/clipboard')
    pasting = true
  }
  const canGo = $derived(params.value?.params.some(({ doc }) => doc === clipboard?.param) ?? false)
  let edited = $state.raw<{ row: ListRow; rows: number[] }>()
  async function askEdit(row: ListRow) {
    const choice = await selected()
    if (!choice?.rows.includes(row.id)) return
    const cells = [String(choice.id ?? row.cells[0]), choice.name]
    edited = { row: { ...row, cells }, rows: choice.rows }
  }
  async function rename({ id, name }: { id?: string; name?: string }) {
    if (!edited) return
    const of = { view: 0, rows: edited.rows }
    if (id !== undefined) await api.call('param/row/set-id', { ...of, id })
    if (name !== undefined) await api.call('param/row/rename', { ...of, name })
  }
  const act = {
    copy: () => dispatch(copy),
    paste: () => dispatch(askPaste),
    duplicate: () => dispatch(duplicate),
    remove: () => dispatch(async () => args && api.call('projectile/rows/delete', args)),
    revert: () => dispatch(async () => api.call('param/row/reset', await ofRows())),
    all: () => dispatch(async () => args && api.call('projectile/rows/select-all', args)),
  }
  const text = (text: 'Ids' | 'Names' | 'IdsAndNames', key: string): MenuItem => ({
    label: t(key),
    tip: t(key + '_TT'),
    onselect: () =>
      dispatch(async () =>
        doc === undefined
          ? undefined
          : platform.writeClipboard(await api.call('projectile/rows/text', { param: doc, text })),
      ),
  })
  const canEdit = $derived(Boolean(panel?.rows.length))
  function rowMenu(row?: ListRow): MenuItem[] {
    const empty = !row?.cells.length
    const disabled = empty && !canEdit
    const n = empty || row?.selected ? (panel?.rows.length ?? 0) : 1
    const id = empty ? panel?.id : Number(row?.cells[0])
    return [
      { heading: t('PARAM_RowWindow_Context_Row_Selection_Count_TT', n) },
      ...(empty || !row
        ? []
        : [
            {
              label: t('PARAM_RowWindow_Edit_Row'),
              tip: t('PARAM_RowWindow_Edit_Row_TT'),
              onselect: () => dispatch(() => askEdit(row)),
            },
          ]),
      { label: t('PARAM_RowWindow_Context_Action_Copy'), shortcut: keyText('Copy'), disabled, onselect: act.copy },
      { label: t('PARAM_RowWindow_Context_Action_Paste') + '…', shortcut: keyText('Paste'), onselect: act.paste },
      {
        label: t('PARAM_RowWindow_Context_Action_Delete'),
        shortcut: keyText('Delete'),
        disabled,
        onselect: act.remove,
      },
      '-',
      {
        label: t('PARAM_RowWindow_Context_Duplicate_Header'),
        shortcut: keyText('Duplicate'),
        disabled,
        onselect: act.duplicate,
      },
      { label: t('PARAM_RowWindow_Duplicate_Options'), onselect: () => (duplicating = true) },
      {
        label: t('PARAM_RowWindow_Context_Action_Revert_to_Default'),
        tip: t('PARAM_RowWindow_Context_Action_Revert_to_Default_TT'),
        disabled: disabled || (n === 1 && row?.vanilla === 'Added'),
        onselect: act.revert,
      },
      {
        label: t('PARAM_RowWindow_Context_Info_Header'),
        disabled,
        items: [
          text('Ids', 'PARAM_RowWindow_Context_Action_Copy_ID'),
          text('Names', 'PARAM_RowWindow_Context_Action_Copy_Name'),
          text('IdsAndNames', 'PARAM_RowWindow_Context_Action_Copy_ID_And_Name'),
        ],
      },
      '-',
      {
        label: l('Open_In_Param_Editor'),
        tip: l('Open_In_Param_Editor_TT'),
        disabled: id == null,
        onselect: () => {
          if (param && id != null) sim.open(param.name, id)
        },
      },
    ]
  }
  const context = 'projectile/rows'
  const withRows = (action: () => void) => () => (doc === undefined ? false : action())
  defineShortcuts([
    { id: 'SelectAll', context, run: withRows(act.all) },
    { id: 'Copy', context, run: withRows(act.copy) },
    { id: 'Paste', context, run: withRows(act.paste) },
    { id: 'Duplicate', context, run: withRows(act.duplicate) },
    { id: 'Delete', context, run: withRows(act.remove) },
  ])
</script>

{#snippet line(row: ListRow)}
  <span class="line">
    <VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark><span class="kit-cut">{row.cells[1]}</span>
  </span>
{/snippet}
{#if params.error && !params.value}
  <ErrorPanel error={params.error} onretry={params.refresh} />
{:else if params.value && !param}
  <EmptyState title={l('List_No_Params')} />
{:else if param && doc !== undefined}
  <div class="rows">
    <div class="tools">
      <Select
        value={String(doc)}
        options={(params.value?.params ?? []).map(({ doc, name, isSpells }) => ({
          value: String(doc),
          label: isSpells ? name + ' (' + l('List_Spell') + ')' : name,
        }))}
        label={l('Window_List')}
        tip={l('List_Param_TT')}
        onselect={(id) => show(Number(id))}
      />
      <div class="actions">
        <Menu icon="Cogs" label={l('Window_List')} items={() => rowMenu()} />
        <div class="search">
          <SearchField
            value={search.text}
            exact={search.exact}
            placeholder={l('List_Filter_Hint')}
            label={l('List_Filter_Hint')}
            onfilter={(text, exact) => void (search = { text, exact })}
            onleave={() => list?.focus()}
          />
        </div>
        <IconButton
          icon="Clone"
          label={t('PARAM_RowWindow_Context_Duplicate_Header')}
          disabled={!canEdit}
          onclick={act.duplicate}
        />
        <IconButton
          icon="Trash"
          label={t('PARAM_RowWindow_Context_Action_Delete')}
          disabled={!canEdit}
          onclick={act.remove}
        />
        <IconButton
          icon="ExternalLink"
          label={l('Open_In_Param_Editor')}
          disabled={panel?.id == null}
          onclick={() => {
            if (panel?.id != null) sim.open(param.name, panel.id)
          }}
        />
      </div>
      {#if panel}<span class="count" role="status">{l('List_Count', count, panel.total)}</span>{/if}
      {#if selection.error}<ErrorPanel compact error={selection.error} onretry={selection.refresh} />{/if}
    </div>
    <div class="list">
      <VirtualList
        bind:this={list}
        bind:count
        source="projectile/rows"
        {args}
        label={l('Window_List')}
        row={line}
        active={panel?.active ?? undefined}
        multiple
        rangeFromActive
        outdated={listOutdated(api.id)}
        menu={rowMenu}
      />
    </div>
  </div>
{/if}

<EditDialog row={edited?.row} count={edited?.rows.length ?? 1} onclose={() => (edited = undefined)} onapply={rename} />
<PasteDialog
  bind:open={pasting}
  {clipboard}
  panel={panel && param && { param: param.doc, paramName: param.name, selected: panel.rows.length }}
  paste={async (place, select) =>
    doc === undefined ? undefined : api.call('projectile/rows/paste', { param: doc, place, select })}
  show={canGo ? show : undefined}
/>
<DuplicateDialog bind:open={duplicating} {duplicate} />

<style>
  .rows,
  .list,
  .tools {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .rows {
    height: 100%;
  }
  .tools {
    gap: 0.3rem;
    padding: 0.3rem;
  }
  .actions,
  .line {
    display: flex;
    gap: 0.3rem;
    align-items: center;
    min-width: 0;
  }
  .actions {
    flex-wrap: wrap;
  }
  .search {
    flex: 1 1 8rem;
    min-width: 0;
  }
  .count {
    color: var(--kit-muted);
  }
  .list {
    flex: 1;
    border-top: 1px solid var(--kit-line);
  }
  .line {
    gap: 0.5rem;
    height: 100%;
    flex: 1;
  }
</style>
