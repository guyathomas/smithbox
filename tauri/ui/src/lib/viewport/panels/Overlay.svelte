<!-- The text over the picture. The mouse goes through it. C#: ViewportOverlay. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { callApp, resource } from '$lib/api'
  import { t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import type { PictureInfo } from '../canvas'
  import type { LiveCamera } from './commands.svelte'
  import { scaleOf } from './scale'

  interface Props {
    viewport: ViewportId
    settings: LiveSettings
    camera: LiveCamera
    /** The one that is shown. */
    picture: PictureInfo | undefined
    /** The editor's own lines. */
    children?: Snippet
  }

  const { viewport, settings, camera, picture, children }: Props = $props()

  /** How often the numbers are read, in milliseconds. */
  const PAUSE = 250

  const round = (value: number) => String(Number(value.toFixed(2)))
  const now = $derived(camera.value)
  const isFlat = $derived(now !== undefined && now.mode !== 'Perspective')
  const scale = $derived(
    isFlat && picture && settings.value?.Viewport_DisplayScaleBar
      ? scaleOf(picture.projection, picture.height / devicePixelRatio)
      : undefined,
  )

  const measures = $derived(settings.value?.Viewport_Display_Profiling ?? false)
  const times = resource(async () => (measures ? await callApp('viewport/frame-times', viewport) : undefined), {
    outdated: () => false,
  })
  $effect(() => {
    if (!measures) return
    const timer = setInterval(() => {
      if (!times.loading && !document.hidden) times.refresh()
    }, PAUSE)
    return () => clearInterval(timer)
  })
</script>

<div class="overlay">
  {#if now && settings.value?.Viewport_DisplayControls}
    <p class="controls">
      {t(isFlat ? 'VIEWPORT_Overlay_OrthoOblique_Controls' : 'VIEWPORT_Overlay_Perspective_Controls')}
    </p>
  {/if}
  {#if now && isFlat && now.slice}
    <p>{t('VIEWPORT_Overlay_Slice', round(now.sliceThickness), round(now.sliceDistance))}</p>
  {/if}
  {@render children?.()}
  {#if measures && times.value}
    {const { cull, build, total, visible, vertices, indices } = $derived(times.value)}
    <div class="profiling">
      <p>{t('VIEWPORT_Overlay_Cull_Time', round(cull))}</p>
      <p>{t('VIEWPORT_Overlay_Work_Creation_Time', round(build))}</p>
      <p>{t('VIEWPORT_Overlay_Scene_Render_CPU_Time', round(total))}</p>
      <p>{t('VIEWPORT_Overlay_Visible_Objects', visible)}</p>
      <p>{t('VIEWPORT_Overlay_Vertex_Buffers_Size', vertices)}</p>
      <p>{t('VIEWPORT_Overlay_Index_Buffers_Size', indices)}</p>
    </div>
  {/if}
</div>
{#if scale}
  <div class="scale" style:width="{scale.width}px">{scale.text}</div>
{/if}

<style>
  .overlay {
    position: absolute;
    inset: 0;
    overflow: hidden;
    padding: 0.4rem 0.6rem;
    pointer-events: none;
    text-shadow: 1px 1px 1px rgb(0 0 0 / 80%);
  }

  .overlay :global(p) {
    margin: 0;
    white-space: pre-line;
  }

  /* The controls also have a permanent help button. In a small dock the
     instructions and timing readout together can cover the entire mesh. */
  @container viewport-image (width < 44rem) or (height < 32rem) {
    .controls {
      display: none;
    }

    .overlay {
      display: flex;
      flex-direction: column;
    }

    .profiling {
      margin-top: auto;
      font-size: 0.82rem;
      line-height: 1.2;
    }

    .overlay:has(+ .scale) .profiling {
      padding-bottom: 3rem;
    }
  }

  .scale {
    position: absolute;
    bottom: 24px;
    left: 16px;
    box-sizing: border-box;
    padding: 0 0.25rem 0.2rem;
    border: solid #fff;
    border-width: 0 2px 2px;
    color: #fff;
    filter: drop-shadow(1px 1px 0 rgb(0 0 0 / 80%));
    line-height: 1;
    pointer-events: none;
    white-space: nowrap;
  }
</style>
