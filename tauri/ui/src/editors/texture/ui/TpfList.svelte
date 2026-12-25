<!-- The TPFs of the container (`TexInternalFileList.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, Progress, t, tooltip, VanillaMark, VirtualList } from '$lib/kit'
  import { defineShortcuts, report } from '$lib/shell'
  import type { TpfInfo } from '../../../bindings/ed-texture/bank'
  import Header from './Header.svelte'
  import { exportFolder, tpfMenu, type TpfActions, type TpfBlocks } from './menus'
  import NameDialog from './NameDialog.svelte'
  import { everything } from './search'
  import { noTextureEdit, noTpfEdit, refuse, run, useSettings, useTextures } from './shared.svelte'
  import { addTextures, exportTextures, replaceFromFolder, type Place } from './transfer'

  const textures = useTextures()
  const { api, view, answer, shared } = textures
  const panel = $derived(textures.panel)
  const settings = useSettings()
  const title = $derived(t('TEXVIEW_InternalFileList_Header_Files'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw(everything)

  const reading = $derived(shared.readingOf(view.view))
  const read = () => void reading.run((options) => api.startTask('texture/view/read', { view: view.view }, options))

  // The colours of a container of the project are known once it was compared with the game's
  const container = $derived(panel?.container?.isOwn ? panel.container.path : undefined)
  const statuses = resource<{ missing: boolean } | null | undefined>(
    async () => {
      const path = container
      return path === undefined ? undefined : api.call('texture/container/statuses', { path })
    },
    { outdated: (event) => event.kind === 'textures-saved' && event.project === api.id },
  )
  $effect(() => {
    if (!container || !statuses.value?.missing || shared.compared.has(container)) return
    shared.compared.add(container)
    void api.startTask('texture/container/compare', { path: container }).done.catch(report)
  })

  const blocks = $derived<TpfBlocks>({
    tpfs: noTpfEdit(panel),
    textures: noTextureEdit(panel),
    isImporting: shared.importing.running,
    copied: panel?.view.copied ?? 0,
    unreadable: panel?.tpf?.unreadable ?? false,
  })
  const place: Place = { api, view: view.view, shared, settings }

  let renaming = $state.raw<TpfInfo>()
  /** With the selected TPF, as it is when something is to be done with it. */
  const withTpf = (blocked: () => string | false, act: (tpf: TpfInfo) => unknown) => () => {
    const why = blocked()
    if (why) return refuse(why)
    if (panel?.tpf) act(panel.tpf)
  }
  const ofTpf = ({ id }: TpfInfo) => ({ view: view.view, tpf: id })
  const [tpfs, content] = [() => blocks.tpfs, () => blocks.textures]
  const readable = () => (blocks.unreadable ? t('TEXVIEW_Tpf_Unreadable_TT') : false)
  const actions: TpfActions = {
    add: () => {
      const { container, tpf } = panel ?? {}
      if (blocks.tpfs) refuse(blocks.tpfs)
      else if (container)
        run(api.call('texture/tpf/add-empty', { view: view.view, doc: container.doc, like: tpf?.id ?? null }))
    },
    duplicate: withTpf(tpfs, (tpf) => run(api.call('texture/tpf/duplicate', ofTpf(tpf)))),
    rename: withTpf(tpfs, (tpf) => (renaming = tpf)),
    remove: withTpf(tpfs, (tpf) => run(api.call('texture/tpf/delete', ofTpf(tpf)))),
    addTextures: withTpf(content, (tpf) => run(addTextures(place, tpf.id, panel?.view.texture ?? null))),
    replaceFolder: withTpf(content, (tpf) => run(replaceFromFolder(place, tpf.id))),
    paste: withTpf(content, (tpf) =>
      run(api.call('texture/entry/paste', { ...ofTpf(tpf), after: panel?.view.texture ?? null })),
    ),
    export: withTpf(readable, (tpf) => run(exportTextures(place, { kind: 'Tpf', tpf: tpf.id }))),
    exportTextures: withTpf(readable, (tpf) => run(exportTextures(place, { kind: 'TpfTextures', tpf: tpf.id }))),
  }
  const menu = () => tpfMenu(panel?.tpf?.name, blocks, settings, actions)

  const context = 'texture/tpfs'
  defineShortcuts([
    { id: 'Paste', context, run: () => actions.paste() },
    { id: 'Duplicate', context, run: () => actions.duplicate() },
    { id: 'Delete', context, run: () => actions.remove() },
  ])

  const tip = ([, unsaved, unreadable]: string[]) =>
    unreadable ? t('TEXVIEW_Tpf_Unreadable_TT') : unsaved ? t('TEXVIEW_FileList_Modified_TT') : undefined
  const noTpf = $derived(panel?.tpf ? false : t('TEXVIEW_TexImport_No_TPF'))
</script>

{#snippet tpf(row: ListRow)}
  <span class={['tpf', { unsaved: row.cells[1], unreadable: row.cells[2] }]} {@attach tooltip(tip(row.cells))}>
    {#if row.cells[1]}{row.cells[0]} *{:else}<VanillaMark status={row.vanilla}>{row.cells[0]}</VanillaMark>{/if}
  </span>
{/snippet}

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="page">
    <Header {title} cog={menu} {search} onsearch={(next) => (search = next)} onleave={() => list?.focus()}>
      <IconButton
        icon="Plus"
        label={t('TEXVIEW_InternalFileList_Context_Add_TPF')}
        tip={t('TEXVIEW_InternalFileList_Context_Add_TPF_TT')}
        disabled={blocks.tpfs}
        onclick={actions.add}
      />
      <IconButton
        icon="Clone"
        label={t('TEXVIEW_InternalFileList_Context_Duplicate_TPF')}
        tip={t('TEXVIEW_InternalFileList_Context_Duplicate_TPF_TT')}
        disabled={blocks.tpfs || noTpf}
        onclick={actions.duplicate}
      />
      <IconButton
        icon="Pencil"
        label={t('TEXVIEW_InternalFileList_Context_Rename_TPF')}
        tip={t('TEXVIEW_InternalFileList_Context_Rename_TPF_TT')}
        disabled={blocks.tpfs || noTpf}
        onclick={actions.rename}
      />
      <IconButton
        icon="Trash"
        label={t('TEXVIEW_InternalFileList_Context_Delete_TPF')}
        tip={t('TEXVIEW_InternalFileList_Context_Delete_TPF_TT')}
        disabled={blocks.tpfs || noTpf}
        onclick={actions.remove}
      />
      <IconButton
        icon="Download"
        label={t('TEXVIEW_Cog_Tpf_Export_TPF')}
        tip={t('TEXVIEW_InternalFileList_Context_TPF_TT', exportFolder(settings))}
        disabled={noTpf || readable()}
        onclick={actions.export}
      />
    </Header>
    {#if panel.view.container !== null && !panel.container}
      {#if reading.running}
        <div class="reading">
          <Progress
            value={reading.info?.progress ?? null}
            label={t('TEXVIEW_Container_Reading')}
            message={reading.info?.message}
          />
        </div>
      {:else if reading.error}
        <ErrorPanel error={reading.error} onretry={read} />
      {/if}
    {:else}
      <VirtualList
        bind:this={list}
        source="texture/tpfs"
        args={{ view: view.view, ...search }}
        label={title}
        row={tpf}
        multiple={false}
        active={panel.view.tpf ?? undefined}
        outdated={textures.partsOutdated}
        {menu}
      >
        {#snippet empty()}
          <EmptyState title={t(search.text ? 'TEXVIEW_List_No_Match' : 'TEXVIEW_Tpfs_No_Container')} />
        {/snippet}
      </VirtualList>
    {/if}
  </div>
{/if}

{#if renaming}
  {const { id, name, stem } = $derived(renaming)}
  <NameDialog
    title={t('TEXVIEW_TpfCommands_Rename_Title')}
    hint={t('TEXVIEW_TpfCommands_Rename_Hint', name)}
    name={stem}
    problem={(name) => api.call('texture/tpf/name-problem', { tpf: id, name })}
    apply={(name) => api.call('texture/tpf/rename', { view: view.view, tpf: id, name })}
    onclose={() => (renaming = undefined)}
  />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .reading {
    padding: 0.5rem;
  }

  .tpf {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    color: var(--ImGui_TextureEditor_ModifiedFile_Text);
  }

  .unreadable {
    color: var(--kit-muted);
  }
</style>
