<!-- The containers with textures, by category (`TexContainerList.cs`). A click opens one in this view. -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import {
    Alias,
    EmptyState,
    ErrorPanel,
    IconButton,
    look,
    Select,
    t,
    tooltip,
    VanillaMark,
    VirtualList,
  } from '$lib/kit'
  import { defineMenus, defineShortcuts } from '$lib/shell'
  import type { TextureCategory } from '../../../bindings/ed-texture/lists'
  import type { ExportWhat } from '../../../bindings/ed-texture/transfer'
  import Header from './Header.svelte'
  import {
    action,
    containerCog,
    containerMenu,
    exportFolder,
    noCopyToProject,
    type ContainerActions,
    type ContainerRow,
  } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { everything } from './search'
  import { refuse, run, useSettings, useTextures } from './shared.svelte'
  import { exportTextures } from './transfer'

  const textures = useTextures()
  const { api, view, answer, shared } = textures
  const panel = $derived(textures.panel)
  const settings = useSettings()
  const truncate = $derived(!!settings.values.TextureViewer_File_List_Truncate_Aliases)
  const title = $derived(t('TEXVIEW_ContainerList_Header_Containers'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw(everything)

  const categories = resource(() => api.call('texture/files/categories'))
  let chosen = $state(shared.categories.get(view.view))
  const category = $derived(chosen ?? categories.value?.[0])
  function choose(id: string) {
    chosen = id as TextureCategory
    shared.categories.set(view.view, chosen)
  }

  $effect(() => view.describe(panel?.texture?.name ?? ''))

  // Selecting a container doesn't open it, and neither does a link
  const reading = $derived(shared.readingOf(view.view))
  let failed: string | undefined
  $effect(() => {
    const path = panel?.view.doc === null ? panel.view.container : null
    if (path === null || path === undefined) failed = undefined
    else if (path !== failed) {
      failed = path
      void reading.run((options) => api.startTask('texture/view/read', { view: view.view }, options))
    }
  })

  // Rust compares files with the game's in the background, and there is no event for each
  $effect(() => {
    let seen: number | undefined
    const timer = setInterval(async () => {
      if (!view.current || document.hidden) return
      const now = await api.call('texture/files/status-version').catch(() => seen)
      if (now !== seen) list?.refresh()
      seen = now
    }, 2000)
    return () => clearInterval(timer)
  })

  const rowOf = ({ cells }: ListRow): ContainerRow => ({
    path: cells[0] ?? '',
    alias: cells[1] ?? '',
    name: cells[2] ?? '',
    isOwn: !!cells[4],
    isPacked: !!cells[5],
  })
  const selected = $derived.by((): ContainerRow | undefined => {
    const path = panel?.view.container
    if (!path) return undefined
    const file = path.slice(path.lastIndexOf('/') + 1)
    const name = file.split('.')[0]!
    // Until it is open nobody knows whose it is
    return { path, name, alias: '', isOwn: panel.container?.isOwn ?? true, isPacked: file.endsWith('.tpfbhd') }
  })

  let copying = $state.raw<{ path: string; name: string }>()
  async function exportAll(path: string, kind: 'ContainerTpfs' | 'ContainerTextures') {
    const doc = await api.startTask('texture/container/open', { path }).done
    const what: ExportWhat = { kind, doc }
    await exportTextures({ api, view: view.view, shared, settings }, what)
  }
  const actions: ContainerActions = {
    copyToProject: (path) => run(api.startTask('texture/container/copy-to-project', { path }).done),
    copyAs: (path, name) => (copying = { path, name }),
    exportTpfs: (path) => run(exportAll(path, 'ContainerTpfs')),
    exportTextures: (path) => run(exportAll(path, 'ContainerTextures')),
  }

  /** What the tool and its shortcut do, whatever panel has the focus. */
  const exportShown = () => {
    const texture = panel?.view.texture
    if (texture == null) return refuse(t('TEXVIEW_TexExport_Log_No_Texture_Viewed'))
    run(exportTextures({ api, view: view.view, shared, settings }, { kind: 'Viewed', texture, overwrite: false }))
  }
  defineShortcuts([
    { id: 'TextureViewer_Export_Texture', context: 'texture', run: exportShown },
    {
      id: 'TextureViewer_Reset_Zoom_Level',
      context: 'texture',
      run: () => void (shared.lookOf(view.view).zoom = 1),
    },
  ])
  defineMenus({
    editor: 'texture',
    more: [
      {
        label: 'TEXVIEW_Tools_Header_Tools',
        items: () => [
          action('TEXVIEW_Tools_Action_Export_Texture', exportShown, {
            disabled: panel?.texture ? false : t('TEXVIEW_No_Texture'),
            shortcut: 'TextureViewer_Export_Texture',
          }),
        ],
      },
    ],
  })
</script>

{#snippet container(row: ListRow)}
  <span class="container" {@attach tooltip(row.cells[3] ? t('TEXVIEW_FileList_Modified_TT') : undefined)}>
    <span class={['path', { unsaved: row.cells[3] }]}>
      {#if row.cells[3]}{row.cells[0]} *{:else}<VanillaMark status={row.cells[4] ? row.vanilla : 'None'}>
          {row.cells[0]}
        </VanillaMark>{/if}
    </span>
    <Alias text={row.cells[1] ?? ''} mode={truncate ? 'cut' : undefined} />
  </span>
{/snippet}

{#if (answer.error && !panel) || categories.error}
  <ErrorPanel error={(answer.error ?? categories.error)!} onretry={() => (answer.refresh(), categories.refresh())} />
{:else if category}
  <div class="page">
    <Header
      {title}
      cog={() => containerCog(selected, settings, actions)}
      {search}
      onsearch={(next) => (search = next)}
      onleave={() => list?.focus()}
    >
      <IconButton
        icon="SignIn"
        label={t('TEXVIEW_ContainerList_Context_Copy_to_Project')}
        tip={t('TEXVIEW_ContainerList_Context_Copy_to_Project_TT')}
        disabled={noCopyToProject(selected)}
        onclick={() => selected && actions.copyToProject(selected.path)}
      />
      <IconButton
        icon="Download"
        label={t('TEXVIEW_Cog_Container_Export_Textures')}
        tip={t('TEXVIEW_ContainerList_Context_All_Textures_TT', exportFolder(settings))}
        disabled={selected ? false : t('TEXVIEW_Tpfs_No_Container')}
        onclick={() => selected && actions.exportTextures(selected.path)}
      />
    </Header>
    <div class="category">
      <Select
        value={category}
        label={t('TEXVIEW_Category_Header')}
        options={(categories.value ?? []).map((id) => ({ value: id, label: t(`TEXVIEW_Category_${id}`) }))}
        onselect={choose}
      />
    </div>
    <VirtualList
      bind:this={list}
      source="texture/files"
      args={{ view: view.view, category, ...search }}
      label={title}
      row={container}
      wrap={!truncate && look.Interface_Alias_Wordwrap_General}
      multiple={false}
      outdated={textures.filesOutdated}
      menu={(row) => (row ? containerMenu(rowOf(row), settings, actions) : [])}
    >
      {#snippet empty()}
        <EmptyState title={t(search.text ? 'TEXVIEW_List_No_Match' : 'TEXVIEW_List_No_Containers')} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

{#if copying}
  {const { path, name } = $derived(copying)}
  <NameDialog
    title={t('TEXVIEW_ContainerList_Copy_As_Title')}
    hint={t('TEXVIEW_ContainerList_Copy_As_Hint', path)}
    {name}
    problem={(name) => api.call('texture/container/copy-as-problem', { path, name })}
    apply={(name) => api.startTask('texture/container/copy-as', { path, name }).done}
    onclose={() => (copying = undefined)}
  />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .category {
    padding: 0 0.3rem 0.3rem;
  }

  .container {
    display: flex;
    gap: 0.5rem;
    min-width: 0;
  }

  .path {
    flex: 0 0 auto;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    color: var(--ImGui_TextureEditor_ModifiedFile_Text);
  }
</style>
