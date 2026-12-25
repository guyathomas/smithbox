<!-- The textures of the TPF (`TexTextureFileList.cs`). -->
<script lang="ts">
  import { EmptyState, ErrorPanel, IconButton, t, VirtualList } from '$lib/kit'
  import { defineShortcuts } from '$lib/shell'
  import type { TextureEntry } from '../../../bindings/ed-texture/bank'
  import Header from './Header.svelte'
  import { exportFolder, textureMenu, type TextureActions, type TpfBlocks } from './menus'
  import { everything } from './search'
  import { noTextureEdit, refuse, run, useSettings, useTextures } from './shared.svelte'
  import { addTextures, exportTextures, replaceTexture, type Place } from './transfer'

  const textures = useTextures()
  const { api, view, answer, shared } = textures
  const panel = $derived(textures.panel)
  const settings = useSettings()
  const title = $derived(t('TEXVIEW_TextureList_Header_Textures'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw(everything)

  const blocks = $derived<TpfBlocks>({
    tpfs: false,
    textures: noTextureEdit(panel),
    isImporting: shared.importing.running,
    copied: panel?.view.copied ?? 0,
    unreadable: panel?.tpf?.unreadable ?? false,
  })
  const place: Place = { api, view: view.view, shared, settings }

  const withTexture =
    (act: (texture: TextureEntry) => Promise<unknown>, blocked: () => string | false = () => blocks.textures) =>
    () => {
      const why = blocked() || (panel?.texture ? false : t('TEXVIEW_No_Texture'))
      if (why) refuse(why)
      else run(act(panel!.texture!))
    }
  const withTpf = (act: (tpf: number, after: number | null) => Promise<unknown>) => () => {
    if (blocks.textures) refuse(blocks.textures)
    else run(act(panel!.tpf!.id, panel!.view.texture))
  }
  const ofTexture = ({ id }: TextureEntry) => ({ view: view.view, texture: id })
  const actions: TextureActions = {
    add: withTpf((tpf, after) => addTextures(place, tpf, after)),
    replace: withTexture((texture) => replaceTexture(place, texture.id)),
    copy: withTexture((texture) => api.call('texture/entry/copy', { texture: texture.id })),
    paste: withTpf((tpf, after) => api.call('texture/entry/paste', { view: view.view, tpf, after })),
    duplicate: withTexture((texture) => api.call('texture/entry/duplicate', ofTexture(texture))),
    remove: withTexture((texture) => api.call('texture/entry/delete', ofTexture(texture))),
    export: withTexture(
      (texture) => exportTextures(place, { kind: 'Texture', texture: texture.id }),
      () => false,
    ),
  }
  const menu = () => textureMenu(panel?.texture?.name, blocks, settings, actions)

  const context = 'texture/textures'
  defineShortcuts([
    { id: 'Copy', context, run: () => actions.copy() },
    { id: 'Paste', context, run: () => actions.paste() },
    { id: 'Duplicate', context, run: () => actions.duplicate() },
    { id: 'Delete', context, run: () => actions.remove() },
  ])
  const noTexture = $derived(panel?.texture ? false : t('TEXVIEW_No_Texture'))
  const noImport = $derived(blocks.textures || blocks.isImporting)
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="page">
    <Header {title} cog={menu} {search} onsearch={(next) => (search = next)} onleave={() => list?.focus()}>
      <IconButton
        icon="Plus"
        label={t('TEXVIEW_InternalFileList_Context_Add_Texture')}
        tip={t('TEXVIEW_InternalFileList_Context_Add_Texture_TT')}
        disabled={noImport}
        onclick={actions.add}
      />
      <IconButton
        icon="Exchange"
        label={t('TEXVIEW_TextureList_Context_Action_Replace')}
        tip={t('TEXVIEW_TextureList_Context_Action_Replace_TT')}
        disabled={noImport || noTexture}
        onclick={actions.replace}
      />
      <IconButton
        icon="Clone"
        label={t('TEXVIEW_TextureList_Context_Action_Duplicate')}
        tip={t('TEXVIEW_TextureList_Context_Action_Duplicate_TT')}
        disabled={blocks.textures || noTexture}
        onclick={actions.duplicate}
      />
      <IconButton
        icon="Trash"
        label={t('TEXVIEW_TextureList_Context_Action_Delete')}
        tip={t('TEXVIEW_TextureList_Context_Action_Delete_TT')}
        disabled={blocks.textures || noTexture}
        onclick={actions.remove}
      />
      <IconButton
        icon="Download"
        label={t('TEXVIEW_TextureList_Context_Action_Export')}
        tip={t('TEXVIEW_TextureList_Context_Action_Export_TT', exportFolder(settings))}
        disabled={noTexture}
        onclick={actions.export}
      />
    </Header>
    <VirtualList
      bind:this={list}
      source="texture/textures"
      args={{ view: view.view, ...search }}
      label={title}
      multiple={false}
      active={panel.view.texture ?? undefined}
      outdated={textures.partsOutdated}
      {menu}
    >
      {#snippet empty()}
        {const key = $derived(search.text ? 'List_No_Match' : panel.tpf ? 'List_No_Textures' : 'TexImport_No_TPF')}
        <EmptyState title={t(`TEXVIEW_${key}`)} />
      {/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
</style>
