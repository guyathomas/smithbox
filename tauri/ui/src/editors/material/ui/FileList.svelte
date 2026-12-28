<!-- The materials of the selected binder (`MaterialFileList.cs`). A click opens one in this view. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { confirm, EmptyState, ErrorPanel, IconButton, t, tooltip, VanillaMark, VirtualList } from '$lib/kit'
  import { defineMenus, defineShortcuts, openTool, settingsOf } from '$lib/shell'
  import type { NameUse } from '../../../bindings/ed-material/edit'
  import Header from './Header.svelte'
  import { exportMenu, fileCog, fileMenu, onOff, saveMenu, settingKeys, type FileActions } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { refuse, run, useMaterials } from './shared.svelte'
  import { copyMaterial, exportMaterial, exportModified, importMaterial, pasteMaterial } from './transfer'
  import { usedBy } from './used'

  const materials = useMaterials()
  const { api, view, answer } = materials
  const panel = $derived(materials.panel)
  const settings = settingsOf(settingKeys)
  const title = $derived(t('MAT_FileList_Header_File_List'))
  let list = $state<ReturnType<typeof VirtualList>>()

  $effect(() => view.describe(panel?.shortName ?? ''))

  /** The selected material, as it is when something is to be done with it. */
  function selected() {
    const { file, shortName, binderName } = panel ?? {}
    return file == null ? undefined : { file, name: shortName ?? '', binder: binderName ?? '' }
  }

  async function remove() {
    const material = selected()
    if (!material) return
    const { usedBy: uses } = await api.call('material/file', { file: material.file })
    const text = [
      t('MAT_FileList_Delete_Confirm', material.name, material.binder),
      t('MAT_FileList_Delete_Warning'),
      usedBy(uses),
    ]
    const accept = t('MAT_FileList_Action_Delete')
    if (await confirm({ title: t('MAT_FileList_Delete_Title'), text: text.join('\n\n'), accept, danger: true }))
      await api.call('material/file/delete', { view: view.view, file: material.file })
  }

  let naming = $state.raw<{ use: NameUse; file: number; name: string; binder: string }>()
  const ask = (use: NameUse) => () => {
    const material = selected()
    if (material) naming = { use, ...material }
  }
  /** For what the selected material is needed. */
  const withFile = (act: (file: number, name: string) => Promise<unknown>) => () => {
    const material = selected()
    if (material) run(act(material.file, material.name))
    else refuse(t('MAT_Tool_No_Material'))
  }
  const actions: FileActions = {
    duplicate: ask('Duplicate'),
    rename: ask('Rename'),
    remove: () => run(remove()),
    copy: withFile((file) => copyMaterial(api, file)),
    paste: withFile((file) => pasteMaterial(api, view.view, file)),
    export: withFile((file, name) => exportMaterial(api, file, name)),
    import: withFile((file) => importMaterial(api, view.view, file)),
  }

  async function undoAll() {
    const { undo } = await api.call('edit/steps', view.history)
    const oldest = undo.at(-1)
    if (!oldest) return
    const title = t('EDITOR_Menubar_Action_Undo_All')
    if (await confirm({ title, text: t('MAT_Undo_All_Prompt', undo.length), accept: title, danger: true }))
      await api.call('edit/undo-to', { ...view.history, step: oldest.id })
  }

  const context = 'material/files'
  defineShortcuts([
    { id: 'Delete', context, run: () => actions.remove() },
    { id: 'Duplicate', context, run: () => actions.duplicate() },
    { id: 'Copy', context, run: () => actions.copy() },
    { id: 'Paste', context, run: () => actions.paste() },
  ])
  defineMenus({
    editor: 'material',
    file: () => saveMenu(settings),
    view: () => [onOff(settings, 'MaterialEditor_Live_Preview', 'MAT_View_Toggle_Live_Preview')],
    edit: () => [{ label: `${t('EDITOR_Menubar_Action_Undo_All')}...`, onselect: () => run(undoAll()) }],
    more: [
      {
        label: 'MAT_Tools_Data_Transfer',
        items: () => [
          { label: t('MAT_Merge_Menu'), tip: t('MAT_Merge_Menu_TT'), onselect: () => openTool('material/merge') },
          '-',
          { heading: t('MAT_Transfer_Menu_Hint') },
          ...exportMenu(panel, (binder) => run(exportModified(api, binder))),
        ],
      },
    ],
  })

  const tip = ([, unsaved, unreadable]: string[]) =>
    unreadable ? t('MAT_FileList_Unreadable_File_TT') : unsaved ? t('MAT_List_Unsaved_TT') : undefined
</script>

{#snippet material(row: ListRow)}
  <span class={['material', { unreadable: row.cells[2] }]} {@attach tooltip(tip(row.cells))}>
    <VanillaMark status={row.vanilla}>{row.cells[0]}{row.cells[1] ? '*' : ''}</VanillaMark>
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="page">
    <Header
      {title}
      cog={() =>
        fileCog(panel, settings, (kinds) => run(api.call('material/view/show-kinds', { view: view.view, kinds })))}
      search={panel.fileSearch}
      onsearch={(text, exact) => api.call('material/view/search-list', { view: view.view, list: 'Files', text, exact })}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="Clone"
        label={t('MAT_FileList_Action_Duplicate')}
        tip={t('MAT_FileList_Action_Duplicate_TT')}
        disabled={panel.file === null}
        onclick={actions.duplicate}
      />
      <IconButton
        icon="Trash"
        label={t('MAT_FileList_Action_Delete')}
        tip={t('MAT_FileList_Action_Delete_TT')}
        disabled={panel.file === null}
        onclick={actions.remove}
      />
    </Header>
    <VirtualList
      bind:this={list}
      source="material/files"
      args={{ view: view.view }}
      label={title}
      row={material}
      multiple={false}
      active={panel.file ?? undefined}
      outdated={materials.outdated}
      menu={(row) => (row && !row.cells[2] ? fileMenu(true, actions) : [])}
    >
      {#snippet empty()}
        <EmptyState title={t(panel.binder === null ? 'MAT_List_Select_Container' : 'MAT_List_No_Match')} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

{#if naming}
  <NameDialog {api} view={view.view} {...naming} onclose={() => (naming = undefined)} />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .material {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unreadable {
    color: var(--kit-muted);
  }
</style>
