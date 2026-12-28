<!-- The GPARAM files of the project. A click opens one in this view. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import {
    Alias,
    aliasMode,
    confirm,
    Dialog,
    EmptyState,
    ErrorPanel,
    IconButton,
    t,
    TextField,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts } from '$lib/shell'
  import { mergeFromFile } from '$lib/merge/from-file'
  import { targetMenu } from '../search_massedit/targets'
  import { pasteItems, transferMenu, transferShortcuts, useTransfer } from '../transfer/actions.svelte'
  import Buttons from '../transfer/Buttons.svelte'
  import Header from './Header.svelte'
  import { fileCog, fileMenu, saveSettings, settingKeys, type FileActions } from './menus'
  import { run, settingsOf, useGparam } from './shared.svelte'

  const gparam = useGparam()
  const { api, view, answer } = gparam
  const panel = $derived(gparam.panel)
  const settings = settingsOf(settingKeys)
  const transfer = useTransfer(api, view, 'Gparam', () => panel)
  let list = $state<ReturnType<typeof VirtualList>>()

  $effect(() => view.describe(panel?.file?.name ?? ''))

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('gparam/files/status-version').catch(() => seen)
      if (now !== seen) list?.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  let copied = $state.raw<{ path: string; name: string }>()
  let copying = $state(false)
  let name = $state('')

  function copyAs() {
    if (!panel?.file) return
    copied = { path: panel.file.path, name: panel.file.name }
    name = copied.name
    copying = true
  }

  async function remove() {
    const file = panel?.file
    if (!file?.isInProject) return
    const text = t(
      file.isInGame ? 'GPARAM_FileList_Delete_Confirm_Text_Revert' : 'GPARAM_FileList_Delete_Confirm_Text_Remove',
      file.path,
    )
    const accept = t('GPARAM_FileList_Delete_Confirm')
    if (await confirm({ title: t('GPARAM_FileList_Delete_Confirm_Title'), text, accept, danger: true })) {
      await api.startTask('gparam/file/delete', { path: file.path }).done
    }
  }

  const actions: FileActions = { copyAs, remove: () => run(remove()) }

  async function undoAll() {
    const { undo } = await api.call('edit/steps', view.history)
    const oldest = undo.at(-1)
    if (!oldest) return
    const title = t('EDITOR_Menubar_Action_Undo_All')
    if (await confirm({ title, text: t('GPARAM_Undo_All_Prompt', undo.length), accept: title, danger: true })) {
      await api.call('edit/undo-to', { ...view.history, step: oldest.id })
    }
  }

  const context = 'gparam/files'
  defineShortcuts([{ id: 'Delete', context, run: () => run(remove()) }, ...transferShortcuts(context, transfer)])
  defineMenus({
    editor: 'gparam',
    file: () => saveSettings(settings.values, settings.set),
    edit: () => [
      { label: `${t('EDITOR_Menubar_Action_Undo_All')}...`, onselect: () => run(undoAll()) },
      ...pasteItems(transfer),
      mergeFromFile(api, view, 'gparam', 'GparamEditor', 'GPARAM_Merge_From_File_Action', [
        'gparam',
        'gparambnd',
        'fltparam',
        'dcx',
        'json',
      ]),
    ],
  })
  const aliasStyle = $derived(aliasMode(settings.values.GparamEditor_File_List_Truncate_Aliases))
</script>

{#snippet file(row: ListRow)}
  <span class="file">
    <VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark>
    <Alias text={row.cells[1] ?? ''} mode={aliasStyle} />
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <Header
      title={t('GPARAM_Editor_File_List')}
      cog={() => fileCog(settings.values, settings.set, panel, actions)}
      search={panel.searches.files}
      onsearch={(text, exact) => gparam.search('Files', text, exact)}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Trash"
        label={t('GPARAM_FileList_Context_Delete_Action')}
        tip={t('GPARAM_FileList_Context_Delete_Action_TT')}
        disabled={!panel.file?.isInProject}
        onclick={actions.remove}
      />
      <Buttons kind="Gparam" act={transfer} />
    </Header>
    <div class="list">
      <VirtualList
        wrap={aliasStyle === 'wrap'}
        bind:this={list}
        source="gparam/files"
        args={{ view: view.view }}
        label={t('GPARAM_Editor_File_List')}
        row={file}
        multiple={false}
        active={panel.file?.row}
        outdated={gparam.outdated}
        menu={(row) => [
          ...fileMenu(row, panel, actions),
          ...transferMenu('Gparam', !!row, transfer),
          ...targetMenu('File', api.id, view.view, row, panel),
        ]}
      >
        {#snippet empty()}<EmptyState title={t('GPARAM_List_No_Match')} />{/snippet}
      </VirtualList>
    </div>
  </div>
{/if}

<Dialog
  bind:open={copying}
  title={t('GPARAM_FileList_Copy_As_Title', copied?.name ?? '')}
  apply={t('GPARAM_FileList_Context_Copy_As_Header')}
  blocked={name.trim() ? false : t('GPARAM_FileList_CopyAs_Filename_Empty')}
  onapply={async () => {
    if (copied) await api.startTask('gparam/file/copy-as', { view: view.view, path: copied.path, name }).done
  }}
>
  <TextField
    value={name}
    oncommit={(text) => (name = text)}
    label={t('GPARAM_FileList_Context_CopyAs_Filename_TT')}
    placeholder={t('GPARAM_FileList_Context_CopyAs_Filename_Hint')}
  />
  <p>{t('GPARAM_FileList_Context_Copy_As_Action_TT')}</p>
</Dialog>

<style>
  .panel,
  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .panel {
    height: 100%;
  }

  .list {
    flex: 1;
  }

  .file {
    display: flex;
    gap: 0.5rem;
    min-width: 0;
  }

  p {
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
