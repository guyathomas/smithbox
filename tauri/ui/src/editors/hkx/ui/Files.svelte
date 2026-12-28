<!-- The files of the chosen binder (`HavokFileView.cs`), and those of all binders with behaviors in the Behavior Editor
     (`HavokFileView_BehaviorList.cs`). It also reads what a click or a link asks for. -->
<script lang="ts">
  import { platform, resource, type ListRow } from '$lib/api'
  import {
    Alias,
    aliasMode,
    look,
    EmptyState,
    ErrorPanel,
    IconButton,
    Progress,
    t,
    TextField,
    tooltip,
    VanillaMark,
    VirtualList,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts, report } from '$lib/shell'
  import type { HavokFileEdit } from '../../../bindings/ed-havok/editor_ui'
  import { follow } from './follow.svelte'
  import Header from './Header.svelte'
  import { editItems, item, onOff, saveSettings, type FileActions } from './menus'
  import { copyText, run, useHavok, useSettings } from './shared.svelte'

  const havok = useHavok()
  const { api, view, of, editor, reading, shared } = havok
  const isBehavior = editor === 'behavior'
  const settings = useSettings()
  const title = $derived(t(isBehavior ? 'BHV_FileList_Header' : 'HAVOK_FileView_Header'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  const info = $derived(havok.info.value)
  const row = $derived(info?.file?.row)
  const picked = $derived(info?.picked.length ?? 0)
  $effect(() => view.describe(info?.file?.name ?? info?.binder?.name ?? ''))
  follow(havok, 'files', () => (list && row !== undefined ? { list, row } : undefined))

  const asked = $derived(info?.asked)
  $effect(() => {
    // The task takes it away
    if (asked) void reading.start(api, asked)
  })

  // The colours of the files need the game's. Once for each binder, or one that can't be read is read forever
  const uncompared = $derived(info?.needsStatuses ? (info.binder?.path ?? '') : undefined)
  $effect(() => {
    if (uncompared === undefined) return
    void reading.compare
      .run((options) => api.startTask('havok/files/compare', of, options))
      .then((error) => error && report(error))
  })

  // ---- The names in all binders with behaviors

  const index = $derived(isBehavior ? info?.index : null)
  const isIndexing = $derived(!!index && index.done < index.total)
  let started = false
  $effect(() => {
    if (!isIndexing || started || shared.indexing.running) return
    started = true
    void shared.indexing
      .run((options) => api.startTask('havok/behavior-files/index', null, options))
      .then((error) => error && report(error))
  })
  $effect(() => {
    if (!shared.indexing.running || !isBehavior) return
    // There is no event for each binder that is read
    const timer = setInterval(() => {
      havok.info.refresh()
      void list?.refresh()
    }, 500)
    return () => clearInterval(timer)
  })

  // ---- What is done with files

  const fixed = $derived(
    !info?.binder?.doc
      ? t('HAVOK_BinderView_No_Source_File_Selected')
      : info.binder.isLoose
        ? t('HAVOK_UI_Loose')
        : null,
  )
  const change = (edit: HavokFileEdit) => run(havok.change(edit))
  /** A copy on its way, so that a paste right after it doesn't miss it. */
  let copying: Promise<unknown> | undefined
  function copy() {
    const copied = havok.settled().then(() => api.call('havok/files/copy', of))
    copying = copied
    run(copied.finally(() => copying === copied && (copying = undefined)))
  }
  async function paste() {
    // Its own failure is shown already
    await copying?.catch(() => {})
    await havok.change({ kind: 'paste' })
  }
  const actions: FileActions = {
    copy,
    paste: () => run(paste()),
    remove: () => change({ kind: 'delete' }),
    jump: () => row !== undefined && list && run(list.reveal(row)),
  }
  const now = $derived({ hasFile: picked > 0, fixed, canPaste: info?.canPaste ?? false })

  async function insert() {
    const paths = await platform.pickFiles({
      title: t('HAVOK_FileView_ContextAction_Insert_Select_HKX_Files'),
      filters: [{ name: 'HKX', extensions: ['hkx', 'dcx'] }],
    })
    if (paths?.length) await havok.change({ kind: 'insert', paths })
  }
  async function exportFiles() {
    await havok.settled()
    const folder = await platform.pickFolder({
      title: t('HAVOK_FileView_ContextAction_Export_Select_Folder'),
      ...(shared.exportFolder ? { folder: shared.exportFolder } : {}),
    })
    if (!folder) return
    shared.exportFolder = folder
    await havok.files((options) => api.startTask('havok/files/export', { ...of, folder }, options))
  }

  defineShortcuts([
    { id: 'Copy', context: `${editor}/files`, run: () => (now.hasFile ? actions.copy() : false) },
    { id: 'Paste', context: `${editor}/files`, run: () => (now.canPaste || copying ? actions.paste() : false) },
    { id: 'Delete', context: `${editor}/files`, run: () => (now.hasFile ? actions.remove() : false) },
  ])
  defineMenus({
    editor,
    file: () => [
      ...saveSettings(settings, isBehavior ? 'BehaviorEditor' : 'HavokEditor'),
      ...(isBehavior ? [onOff(settings, 'BehaviorEditor_Update_Name_Tables', 'HAVOK_Menubar_Update_Name_Tables')] : []),
    ],
    edit: () => [
      ...editItems(actions, now),
      item('HAVOK_FileView_ContextAction_Insert', () => run(insert()), {
        tip: t('HAVOK_UI_Insert_TT'),
        disabled: fixed ?? false,
      }),
    ],
  })

  const cog = (): MenuItem[] =>
    isBehavior
      ? [
          onOff(settings, 'BehaviorEditor_FileList_Display_Full_Path', 'HAVOK_Cog_Full_Paths'),
          onOff(settings, 'BehaviorEditor_FileList_Display_Aliases', 'HAVOK_Cog_Aliases'),
          onOff(settings, 'BehaviorEditor_FileList_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
          '-',
          onOff(settings, 'BehaviorEditor_FileList_Show_Support_Files', 'BHV_Havok_Cog_Support_Files'),
        ]
      : [
          onOff(settings, 'HavokEditor_FileList_Display_Full_Path', 'HAVOK_Cog_Full_Paths'),
          onOff(settings, 'HavokEditor_FileList_Display_Aliases', 'HAVOK_Cog_Show_Aliases'),
          onOff(settings, 'HavokEditor_FileList_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
        ]
  const isCut = $derived(
    settings.values[isBehavior ? 'BehaviorEditor_FileList_Truncate_Aliases' : 'HavokEditor_FileList_Truncate_Aliases'],
  )

  let named = $state.raw<{ path: string; name: string }>()
  function menu(row: ListRow | undefined): MenuItem[] {
    if (!row?.cells.length) return editItems(actions, now).slice(1, 2)
    const path = row.cells[3] ?? ''
    named = { path, name: row.cells[4] ?? '' }
    // The click that opens the menu selects the row, which has yet to arrive
    const count = row.selected ? picked : 1
    const compressed = row.selected ? (info?.compressed ?? 0) : path.endsWith('.dcx') ? 1 : 0
    const loose = info?.binder?.isLoose ? t('HAVOK_UI_Loose') : null
    return [
      item('HAVOK_FileView_ContextAction_CopyName', () => copyText(row.cells[4] ?? ''), {
        tip: t('HAVOK_FileView_ContextAction_CopyName_TT'),
      }),
      '-',
      ...editItems(actions, { hasFile: true, fixed: loose, canPaste: now.canPaste }),
      {
        label: t('HAVOK_FileView_ContextAction_Rename'),
        tip: t('HAVOK_UI_Rename_TT'),
        disabled: loose ?? false,
        items: [{ fields: rename }],
      },
      '-',
      item('HAVOK_FileView_ContextAction_Compress', () => change({ kind: 'compress' }), {
        tip: t('HAVOK_FileView_ContextAction_Compress_TT'),
        disabled: loose ?? (compressed === count ? t('HAVOK_UI_Compressed') : false),
      }),
      {
        label: t('HAVOK_FileView_ContextAction_ChangeCompression'),
        tip: t('HAVOK_FileView_ContextAction_ChangeCompression_TT'),
        disabled: loose ?? (compressed ? false : t('HAVOK_UI_Not_Compressed')),
        items: (info?.compressions ?? []).map((compression) => ({
          label: compression,
          onselect: () => change({ kind: 'recompress', compression }),
        })),
      },
      '-',
      item('HAVOK_FileView_ContextAction_Insert', () => run(insert()), {
        tip: t('HAVOK_UI_Insert_TT'),
        disabled: loose ?? false,
      }),
      item('HAVOK_FileView_ContextAction_Export', () => run(exportFiles()), { tip: t('HAVOK_UI_Export_TT') }),
    ]
  }
  const aliasStyle = $derived(aliasMode(isCut, !isBehavior && look.Interface_Alias_Wordwrap_General))
</script>

{#snippet rename()}
  {#if named}
    <div class="rename">
      <TextField
        value={named.name}
        target={named.path}
        label={t('HAVOK_UI_New_Name')}
        oncommit={(name, path) => havok.change({ kind: 'rename', path, name })}
      />
    </div>
  {/if}
{/snippet}

{#snippet file({ cells, vanilla }: ListRow)}
  <VanillaMark status={vanilla}>{cells[0]}{cells[2] ? '*' : ''}</VanillaMark>
  <Alias text={cells[1] ?? ''} mode={aliasStyle} />
{/snippet}

{#if havok.info.error && !info}
  <ErrorPanel error={havok.info.error} onretry={havok.info.refresh} />
{:else}
  <div class="panel">
    <Header {title} {cog} onsearch={(text, exact) => (search = { text, exact })} onleave={() => list?.focus()}>
      <IconButton
        icon="Crosshairs"
        label={t('BHV_Cog_Jump_To_Selection')}
        tip={t('BHV_FileList_Jump_TT')}
        disabled={row === undefined}
        onclick={actions.jump}
      />
    </Header>
    {#if isIndexing && index}
      <Progress
        value={index.total ? index.done / index.total : null}
        label={t('BHV_Havok_Indexing', index.done, index.total)}
      />
    {/if}
    {#if reading.show.running && !info?.file?.doc}
      <Progress value={null} label={t('HAVOK_UI_Reading', info?.binder?.name ?? '')} />
    {/if}
    {#if shared.files.running}
      <Progress
        value={shared.files.info?.progress ?? null}
        label={t('HAVOK_UI_Working')}
        oncancel={() => shared.files.cancel()}
      />
    {/if}
    {#if info?.error}
      <ErrorPanel error={info.error} compact />
    {/if}
    <VirtualList
      wrap={aliasStyle === 'wrap'}
      bind:this={list}
      source={isBehavior ? 'havok/behavior-files' : 'havok/files'}
      args={{ view: view.view, ...search }}
      label={title}
      row={file}
      active={row}
      outdated={havok.outdated}
      {menu}
    >
      {#snippet empty()}
        {#if !isIndexing && !reading.show.running}
          <EmptyState
            title={t(
              search.text
                ? 'HAVOK_UI_No_Match'
                : isBehavior
                  ? 'BHV_Havok_No_Behbnds'
                  : info?.binder
                    ? 'HAVOK_UI_No_Files'
                    : 'HAVOK_FileView_No_Source_File_Selected',
            )}
          />
        {/if}
      {/snippet}
    </VirtualList>
    {#if info?.hidden || picked > 1}
      <div class="notes">
        {#if picked > 1}
          <span {@attach tooltip(t('HAVOK_FileView_Selection_Count_TT'))}>
            {t('HAVOK_FileView_Selection_Count', picked)}
          </span>
        {/if}
        {#if info?.hidden}
          <span {@attach tooltip(t('HAVOK_FileView_Hidden_Files_TT'))}>
            {t('HAVOK_FileView_Hidden_Files', info.hidden)}
          </span>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .rename {
    width: 18rem;
    padding: 0.2rem 0.6rem;
  }

  .notes {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0 1rem;
    padding: 0.3rem 0.6rem;
    color: var(--kit-muted);
  }
</style>
