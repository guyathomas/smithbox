<!-- The selected texture (`TexDisplayViewport.cs`), and below it how an import or export goes. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, Menu, t, Toolbar, type MenuItem } from '$lib/kit'
  import { keyText } from '$lib/shell'
  import type { TextureLevels } from '../../../bindings/ed-texture/pictures'
  import { useLayout } from '../layout/shared.svelte'
  import Overlay from '../layout/Overlay.svelte'
  import { action, exportFolder, onOff } from './menus'
  import Picture from './Picture.svelte'
  import { run, useSettings, useTextures } from './shared.svelte'
  import Transfers from './Transfers.svelte'
  import { exportTextures } from './transfer'
  import { zoomIn, zoomOut } from './zoom'

  const textures = useTextures()
  const { api, view, answer, shared } = textures
  const panel = $derived(textures.panel)
  const settings = useSettings()
  const look = shared.lookOf(view.view)
  const texture = $derived(panel?.view.texture ?? null)
  const layout = useLayout()
  let overlay = $state<ReturnType<typeof Overlay>>()

  // An edit can give it another image
  const levels = resource<{ texture: number; info: TextureLevels; version: number } | undefined>(async () => {
    const id = texture
    const version = panel?.container?.version ?? 0
    if (id === null) return undefined
    return { texture: id, info: await api.startTask('texture/image/info', { texture: id }).done, version }
  })
  const shown = $derived(levels.value?.texture === texture ? levels.value : undefined)

  let last: number | null = null
  $effect(() => {
    if (texture === last) return
    last = texture
    look.level = undefined
    look.slice = 0
  })
  const size = $derived(shown?.info.levels[Math.min(look.level ?? 0, shown.info.levels.length - 1)])
  const slice = $derived(Math.min(look.slice, (size?.slices ?? 1) - 1))

  let pixel = $state.raw<{ x: number; y: number }>()

  const resetTip = $derived(t('TEXVIEW_Cog_Viewer_Zoom_Reset_TT', keyText('TextureViewer_Reset_Zoom_Level') || '-'))
  const exportTip = $derived(t('TEXVIEW_Cog_Viewer_Export_TT', exportFolder(settings)))
  const noTexture = $derived(texture === null ? t('TEXVIEW_No_Texture') : false)
  const zoom = {
    in: () => void (look.zoom = zoomIn(look.zoom)),
    out: () => void (look.zoom = zoomOut(look.zoom)),
    reset: () => void (look.zoom = 1),
  }
  const exportShown = () => {
    if (texture !== null)
      run(exportTextures({ api, view: view.view, shared, settings }, { kind: 'Viewed', texture, overwrite: false }))
  }

  /** The mip levels and slices, for a texture with more than one. */
  function parts(): MenuItem[] {
    const all = shown?.info.levels ?? []
    const slices = size?.slices ?? 1
    const levelItems = [
      {
        label: t('TEXVIEW_Viewer_Level_Auto'),
        checked: look.level === undefined,
        onselect: () => (look.level = undefined),
      },
      ...all.map(({ width, height }, index) => ({
        label: `${index}: ${width} x ${height}`,
        checked: look.level === index,
        onselect: () => (look.level = index),
      })),
    ]
    const sliceItems = Array.from({ length: Math.min(slices, 256) }, (_, index) => ({
      label: `${index}`,
      checked: slice === index,
      onselect: () => (look.slice = index),
    }))
    return [
      ...(all.length > 1
        ? [{ label: t('TEXVIEW_Viewer_Level'), tip: t('TEXVIEW_Viewer_Level_TT'), items: levelItems }]
        : []),
      ...(slices > 1
        ? [{ label: t('TEXVIEW_Viewer_Slice'), tip: t('TEXVIEW_Viewer_Slice_TT'), items: sliceItems }]
        : []),
    ]
  }
  const cog = (): MenuItem[] => {
    const more = parts()
    return [
      action('TEXVIEW_Cog_Viewer_Zoom_In', zoom.in),
      action('TEXVIEW_Cog_Viewer_Zoom_Out', zoom.out),
      action('TEXVIEW_Cog_Viewer_Zoom_Reset', zoom.reset, {
        tip: resetTip,
        shortcut: 'TextureViewer_Reset_Zoom_Level',
      }),
      action('TEXVIEW_Tools_Action_Export_Texture', exportShown, {
        tip: exportTip,
        disabled: noTexture,
        shortcut: 'TextureViewer_Export_Texture',
      }),
      '-',
      onOff(settings, 'TextureViewerLayout_ShowCells', 'TEXVIEW_Layout_Show_Cells'),
      onOff(settings, 'TextureViewerLayout_ShowNames', 'TEXVIEW_Layout_Show_Names'),
      ...(more.length ? ['-' as const, ...more] : []),
    ]
  }
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="page">
    <Toolbar label={t('TEXVIEW_Window_Viewer')}>
      <Menu icon="Cogs" label={t('TEXVIEW_List_Options', t('TEXVIEW_Window_Viewer'))} items={cog} />
      <IconButton
        icon="SearchMinus"
        label={t('TEXVIEW_Cog_Viewer_Zoom_Out')}
        tip={t('TEXVIEW_Cog_Viewer_Zoom_Out_TT')}
        onclick={zoom.out}
      />
      <IconButton
        icon="SearchPlus"
        label={t('TEXVIEW_Cog_Viewer_Zoom_In')}
        tip={t('TEXVIEW_Cog_Viewer_Zoom_In_TT')}
        onclick={zoom.in}
      />
      <IconButton icon="Undo" label={t('TEXVIEW_Cog_Viewer_Zoom_Reset')} tip={resetTip} onclick={zoom.reset} />
      <IconButton
        icon="Download"
        label={t('TEXVIEW_Tools_Action_Export_Texture')}
        tip={exportTip}
        disabled={noTexture}
        onclick={exportShown}
      />
      <span class="zoom">{Math.round(look.zoom * 100)}%</span>
      {#if shown && size}
        <span class="about kit-cut">
          {size.width} x {size.height}, {shown.info.format}{shown.info.kind === 'Texture' ? '' : `, ${shown.info.kind}`}
          {#if pixel}<span class="pixel">{t('TEXVIEW_Viewer_Pixel', pixel.x, pixel.y)}</span>{/if}
        </span>
      {/if}
    </Toolbar>
    {#if shown}
      <Picture
        texture={shown.texture}
        info={shown.info}
        version={shown.version}
        {look}
        {slice}
        label={panel.texture?.name ?? ''}
        onpoint={(at) => (pixel = at)}
        onkeydown={(event) => overlay?.onkeydown(event)}
      >
        {#snippet children(zoom)}
          {#if layout.value?.layout && layout.value.sheet?.texture === shown.texture}
            <Overlay
              bind:this={overlay}
              layout={layout.value.layout}
              sheet={layout.value.sheet}
              {zoom}
              {look}
              {settings}
            />
          {/if}
        {/snippet}
      </Picture>
    {:else if levels.error && texture !== null}
      <ErrorPanel error={levels.error} onretry={levels.refresh} />
    {:else if texture === null}
      <div class="empty"><EmptyState title={t('TEXVIEW_No_Texture')} /></div>
    {:else}
      <div class="empty"></div>
    {/if}
    <Transfers {shared} />
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .zoom {
    min-width: 3rem;
    align-self: center;
  }

  .about {
    align-self: center;
    color: var(--kit-muted);
  }

  .pixel {
    margin-left: 1rem;
  }

  .empty {
    flex: 1;
    min-height: 0;
  }
</style>
