<!-- The fields and params of the selected material, or its samplers or textures (`MaterialProperties.cs`). What is about the whole
     material, such as its problems, is above the parameters. -->
<script lang="ts">
  import { setContext } from 'svelte'
  import type { PropertyRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate, settingsOf } from '$lib/shell'
  import type { PropertySection } from '../../../bindings/ed-material/edit'
  import About from './About.svelte'
  import { useInfo } from './info.svelte'
  import Header from './Header.svelte'
  import { onOff, settingKeys } from './menus'
  import PickTexture from './PickTexture.svelte'
  import { entryMenu, TEXTURES, textureMenu, type TexturePart } from './rows'
  import { copyText, run, useMaterials } from './shared.svelte'

  const { section }: { section: PropertySection } = $props()

  const materials = useMaterials()
  const { api, view, answer, shared } = materials
  const panel = $derived(materials.panel)
  const settings = settingsOf(settingKeys)
  const info = useInfo(materials)
  const isTextures = $derived(section === 'Textures')
  const title = $derived(t(isTextures ? 'MAT_Properties_Header_Textures' : 'MAT_Properties_Header_Parameters'))
  const textures = materials.textureScan()
  const hasScan = $derived(!!textures.value?.scannedAt)

  let picking = $state.raw<{ file: number; index: number; name: string }>()
  const pick = (path: string, name: string) => {
    const index = /^(?:Samplers|Textures)\[(\d+)\]/.exec(path)?.[1]
    if (panel?.file != null && index !== undefined) picking = { file: panel.file, index: Number(index), name }
  }
  setContext<TexturePart>(TEXTURES, {
    get showsPictures() {
      return settings.values.MaterialEditor_Textures_Display_Preview ?? false
    },
    get hasScan() {
      return hasScan
    },
    shared,
    pick,
  })

  const scan = () =>
    void shared.textureScan.run((options) => api.startTask('material/textures/scan', undefined, options))
  const revert = () => {
    if (panel?.file != null) run(api.call('material/file/revert', { view: view.view, file: panel.file }))
  }
  const canRevert = $derived(info.value?.vanilla === 'Modified')
  const revertTip = $derived(
    [t('MAT_Vanilla_Revert_Material_TT'), canRevert ? '' : t('MAT_Cog_Revert_Not_Modified_TT')]
      .filter(Boolean)
      .join('\n\n'),
  )
  const scanLabel = $derived(t(hasScan ? 'MAT_Texture_Rescan' : 'MAT_Texture_Scan'))

  const cog = (): MenuItem[] => [
    ...(isTextures
      ? [onOff(settings, 'MaterialEditor_Textures_Display_Preview', 'MAT_Cog_Texture_Previews')]
      : [{ label: t('MAT_Vanilla_Revert_Material'), tip: revertTip, disabled: !canRevert, onselect: revert }]),
    onOff(settings, 'MaterialEditor_Properties_Display_Community_Names', 'MAT_Cog_Community_Names'),
    onOff(settings, 'MaterialEditor_Properties_Display_Type_Column', 'MAT_Cog_Type_Column'),
    ...(isTextures
      ? [
          '-' as const,
          {
            label: scanLabel,
            tip: t('MAT_Texture_Scan_TT'),
            disabled: shared.textureScan.running,
            onselect: scan,
          },
        ]
      : []),
  ]

  function menu(row: PropertyRow): MenuItem[] {
    if (panel?.file == null) return []
    const place = { api, view: view.view, file: panel.file }
    return [
      ...entryMenu(row, place),
      ...textureMenu(row, {
        shared,
        hasScan,
        pick,
        scan,
        scanLabel,
        copy: copyText,
        open: (link) => run(navigate(link, api.id)),
      }),
    ]
  }

  const target = $derived(
    panel?.file == null
      ? null
      : { source: isTextures ? 'material/textures' : 'material/parameters', objects: [panel.file], view: view.view },
  )
  const search = $derived(isTextures ? panel?.textureSearch : panel?.parameterSearch)
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && search}
  <div class="page">
    <Header {title} {cog} {search} onsearch={(text, exact) => materials.search(section, { text, exact })}>
      {#if isTextures}
        <IconButton
          icon="Refresh"
          label={scanLabel}
          tip={t('MAT_Texture_Scan_TT')}
          disabled={shared.textureScan.running}
          onclick={scan}
        />
      {:else}
        <IconButton
          icon="Undo"
          label={t('MAT_Vanilla_Revert_Material')}
          tip={revertTip}
          disabled={!canRevert}
          onclick={revert}
        />
      {/if}
    </Header>
    {#if panel.file !== null}
      <About {materials} info={info.value} {section} />
    {/if}
    <div class="grid">
      {#if target}
        <PropertyGrid {target} history={view.history} label={title} {menu} />
      {:else}
        <EmptyState title={t('MAT_Tool_No_Material')} />
      {/if}
    </div>
  </div>
{/if}

{#if picking}
  <PickTexture
    name={picking.name}
    onpick={(texture) => {
      const { file, index } = picking!
      return api.call('material/entry/set-texture', { view: view.view, file, index, texture })
    }}
    onclose={() => (picking = undefined)}
  />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .grid {
    flex: 1;
    min-height: 0;
  }
</style>
