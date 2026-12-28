<!-- The maps of one view, including filters, overlays and the map tools' additions. -->
<script lang="ts">
  import { ApiError, callApp, resource, useProject } from '$lib/api'
  import { mountTransport } from '$lib/preview/animation.svelte'
  import { ColorField, Dialog, ErrorPanel, IconButton, RangeField, t, type MenuItem } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { openTool, shell, useView } from '$lib/shell'
  import { editorViewport, Labels, Viewport, ViewportStatus } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { FrameScope, MapPicture, PresetView } from '../../../bindings/ed-map/scene'
  import { mountRecorder, releaseRecorder } from '../recording/recorder.svelte'
  import RegionIcons from './RegionIcons.svelte'
  import Dressing from './Dressing.svelte'
  import { isOf, run, sharedOf } from './shared.svelte'
  import { filtersOf, presetFilters, regionName } from './viewport-filters'
  import WalkOverlay from '../../maptools/first-person/WalkOverlay.svelte'
  import { navigationFilter } from '../../maptools/nav/filter'
  import Compass from '../../maptools/overlays/Compass.svelte'
  import Quick from '../../maptools/overlays/Quick.svelte'
  import Distance from '../../maptools/overlays/Distance.svelte'
  import { mountEffects } from '../../maptools/overlays/effect-playback.svelte'
  import { act, guides, patrol } from '../../maptools/overlays/shared'
  import { increment, position, rotation } from '../../maptools/transform/shared'

  let {
    viewport = $bindable(),
    hasMap = $bindable(),
    active,
    focused,
    axis,
  }: {
    viewport?: number | undefined
    hasMap?: boolean | undefined
    active: boolean
    focused: boolean
    axis: { other: number; view: PresetView } | undefined
  } = $props()

  const api = useProject()
  const view = useView()
  const settings = liveSettings()
  const guide = guides(api, () => view.view)
  const walker = $derived(sharedOf(api.id).walk(view.view))
  const walking = $derived(active && walker.current?.walking)
  const hideHelpers = $derived(walking && settings.value?.MapEditor_FirstPerson_Hide_Helpers)
  let appearance = $state(false)
  let dressing = $state(false)
  const iconColor = $derived.by(() => {
    const value = settings.value?.MapEditor_Region_Icon_Color
    if (!value) return { r: 0, g: 0, b: 1, a: 1 }
    // The original default is in decimal RGB. The color picker saves RGB in the range 0..255.
    const scale = Math.max(value.X, value.Y, value.Z) <= 1 ? 1 : 255
    return { r: value.X / scale, g: value.Y / scale, b: value.Z / scale, a: 1 }
  })
  let oriented: number | undefined
  const scene = editorViewport<MapPicture>({
    api,
    settings,
    materials: true,
    active: () => active,
    beforeRelease: (id) => releaseRecorder(api, id),
    open: () => api.startTask('map/viewport/open', { view: view.view }).done,
    draw: async (viewport, reload) => {
      const index = view.view
      const picture = await api.startTask('map/viewport/sync', { viewport, reload }).done
      // Initial geometry loading frames the map. Apply the axis afterwards and only once.
      if (axis && oriented !== viewport) {
        try {
          await api.call('map/viewport/look-as', { viewport, ...axis })
        } catch (error) {
          if (ApiError.from(error).code !== 'NotFound' || scene.id !== viewport) throw error
          // The source was closed during the load. Keep the new canvas's own focus.
          await callApp('viewport/set-camera', { viewport, change: { kind: 'mode', mode: 'Orthographic' } })
          await callApp('viewport/set-camera', { viewport, change: { kind: 'view', view: axis.view } })
        }
        oriented = viewport
      }
      const revision = sharedOf(api.id).sceneRevision
      revision[index] = (revision[index] ?? 0) + 1
      return picture
    },
    outdated: (event, last) => {
      if (isOf(event, api.id, view.view)) return true
      if (event.kind === 'settings-changed') {
        if (!event.keys.length) return 'reload'
        if (
          event.keys.some(
            (key) =>
              key.startsWith('GFX_') ||
              key.startsWith('Viewport_Collision_') ||
              key.startsWith('Viewport_Navmesh_') ||
              key === 'Viewport_Enable_Texturing' ||
              key === 'Viewport_Enable_Model_Masks' ||
              key === 'MapEditor_Enable_Character_Composition' ||
              key.startsWith('MapEditor_ModelLoad_') ||
              key.startsWith('MapEditor_TextureLoad_') ||
              key === 'MapEditor_BasicFilter_ObjectCollision' ||
              (key.startsWith('MapEditor_Display_') && key.endsWith('_Collision')),
          )
        )
          return 'reload'
        return event.keys.some(
          (key) =>
            key.startsWith('MapEditor_') ||
            key.startsWith('Viewport_Map_') ||
            key.startsWith('Viewport_GI_') ||
            key.startsWith('Viewport_Edge_') ||
            key.startsWith('Viewport_Wall_') ||
            key === 'Viewport_Render_Mode',
        )
      }
      return (
        event.kind === 'doc-changed' &&
        event.project === api.id &&
        (!last || event.docs.some((doc) => last.docs.includes(doc)))
      )
    },
  })
  $effect(() => {
    viewport = scene.id
    hasMap = !!scene.picture?.active
  })
  const nav = navigationFilter(
    api,
    () => view.view,
    () => (focused ? scene.id : undefined),
  )
  // Inactive canvases still show the shared overlay toggle. Only the focused
  // canvas may attach or reload its layer in response to an event.
  const navigation = resource(
    async () => {
      if (focused) return nav.read()
      if (scene.id !== undefined) return api.call('map/navigation/maps', { view: view.view })
    },
    {
      outdated: (event) =>
        (event.kind === 'doc-changed' && event.project === api.id) ||
        (isOf(event, api.id, view.view) &&
          event.kind === 'view-changed' &&
          (event.change === 'Opened' || event.change === 'Filter' || event.change === 'Active')),
    },
  )
  const shown = $derived(scene.picture)
  const effects = mountEffects(
    api,
    () => view.view,
    () => (focused && scene.picture ? scene.id : undefined),
    settings,
  )
  const overlays = resource(
    async () => {
      if (focused && scene.id !== undefined && scene.picture) await api.call('map/overlays/draw', view.view)
    },
    { outdated: () => false },
  )
  const groups = resource(
    async () => {
      if (focused && scene.id !== undefined) await api.call('map/display/sync', view.view)
    },
    {
      outdated: (event) =>
        (event.kind === 'doc-changed' && event.project === api.id) ||
        (isOf(event, api.id, view.view) &&
          event.kind === 'view-changed' &&
          (event.change === 'Opened' || event.change === 'Active')),
    },
  )
  // Boxes can also be shown with the tool closed. A remounted scene gets a
  // new layer even if no document has changed.
  const forbidden = resource(
    async () => {
      if (!focused || scene.id === undefined) return
      await api.call('map/forbidden/overlay', view.view)
    },
    {
      outdated: (event) =>
        (event.kind === 'doc-changed' && event.project === api.id) ||
        (isOf(event, api.id, view.view) &&
          event.kind === 'view-changed' &&
          (event.change === 'Opened' || event.change === 'Filter' || event.change === 'Active')) ||
        (event.kind === 'settings-changed' &&
          (!event.keys.length || event.keys.some((key) => key.includes('Forbidden_Region')))),
    },
  )
  mountTransport(
    api,
    () => scene.id,
    () => scene.picture,
  )
  const transport = mountRecorder(
    api,
    () => scene.id,
    () => active,
  )
  const recorder = $derived(transport.current)
  const game = $derived(shell.gameOf(api.id))
  const types = $derived(filtersOf(game))
  const layers = [
    ['Low', 'MapEditor_Display_Low_Collision'],
    ['High', 'MapEditor_Display_High_Collision'],
    ['Fall', 'MapEditor_Display_FallProtection_Collision'],
  ] as const

  function region(name: string | null, shown: boolean) {
    if (scene.id !== undefined) run(api.call('map/viewport/region', { viewport: scene.id, name, shown }))
  }
  const buttons = $derived.by(() => {
    const config = settings.value
    if (!config) return []
    const id = view.view
    return types.flatMap(({ key, icon, name }) => {
      const item = {
        key,
        icon,
        label: t(`${name}_Title`),
        tip: t(`${name}_TT`),
        checked: config[key],
        disabled: false,
        onselect: () => run(settings.change({ [key]: !config[key] })),
      }
      const maps = navigation.value
      if (key !== 'MapEditor_BasicFilter_Navmesh' || !maps?.maps.some((map) => map.available)) return [item]
      return [
        {
          ...item,
          checked: maps.overlay,
          disabled: nav.busy || maps.loading,
          onselect: () => run(nav.toggle(id, maps.overlay)),
        },
        {
          ...item,
          key: 'models',
          label: t('MAP_Filters_Navmesh_Models_Title'),
          tip: t('MAP_Filters_Navmesh_Models_TT'),
        },
      ]
    })
  })
  function filters(): MenuItem[] {
    const config = settings.value
    if (!config) return []
    const presets = ([1, 2, 3, 4, 5, 6] as const).map((index) => {
      const preset = config[`Viewport_Filter_Preset_${index}`]
      return { label: preset.Name, onselect: () => run(settings.change(presetFilters(preset.Filters))) }
    })
    const layersShown = layers.filter(([, key]) => config[key]).length
    const collision = layers.map(([text, key]) => {
      const disabled = layersShown === 1 && config[key]
      return {
        label: t(`VIEWPORT_Editor_Map_${text}`),
        checked: config[key],
        disabled,
        tip: disabled ? t('VIEWPORT_Editor_Map_Layer_Tip') : undefined,
        onselect: () => run(settings.change({ [key]: !config[key] })),
      }
    })
    const regions =
      shown?.regions.map(({ name, count, shown }) => {
        const label = regionName(game, name)
        return {
          label: t('VIEWPORT_Editor_Map_Region', label, count),
          tip: t('MAP_Filters_Specific_Toggle_TT', label),
          checked: shown,
          onselect: () => region(name, !shown),
        }
      }) ?? []
    return [
      { label: t('VIEWPORT_Editor_Map_Filters'), items: buttons },
      { label: t('VIEWPORT_Editor_Map_Presets'), items: presets },
      { label: t('VIEWPORT_Editor_Map_Layers'), items: collision },
      { label: t('MAP_ToolWindow_Viewport_Filters'), onselect: () => openTool('map/overlays') },
      ...(guide.value?.patrol == null
        ? []
        : [
            {
              label: patrol(''),
              shortcut: 'MapEditor_Toggle_Patrol_Route_Visuals' as const,
              checked: guide.value.patrol,
              onselect: () => act(api, view.view, { Patrol: null }),
            },
          ]),
      {
        label: t('MAP_Dressing'),
        onselect: () => {
          dressing = true
        },
      },
      {
        label: t('VIEWPORT_Editor_Map_Regions'),
        items: [
          {
            label: t('VIEWPORT_Region_Icons'),
            checked: config.MapEditor_Region_Icons,
            onselect: () => run(settings.change({ MapEditor_Region_Icons: !config.MapEditor_Region_Icons })),
          },
          {
            label: t('VIEWPORT_Region_Icons_Occlusion'),
            checked: config.MapEditor_Region_Icon_Occlusion,
            disabled: !config.MapEditor_Region_Icons,
            onselect: () =>
              run(settings.change({ MapEditor_Region_Icon_Occlusion: !config.MapEditor_Region_Icon_Occlusion })),
          },
          {
            label: t('VIEWPORT_Region_Icons_Settings'),
            disabled: !config.MapEditor_Region_Icons,
            onselect: () => {
              appearance = true
            },
          },
          {
            label: t('MAP_Filters_Common_Toggle_Region_Visibility_ON'),
            tip: t('MAP_Filters_Common_Toggle_Region_Visibility_ON_TT'),
            onselect: () => region(null, true),
          },
          {
            label: t('MAP_Filters_Common_Toggle_Region_Visibility_OFF'),
            tip: t('MAP_Filters_Common_Toggle_Region_Visibility_OFF_TT'),
            onselect: () => region(null, false),
          },
          ...regions,
        ],
      },
    ]
  }
  function frame(scope: FrameScope) {
    if (scene.id !== undefined) run(api.call('map/viewport/frame', { viewport: scene.id, scope }))
  }
  function actions(): MenuItem[] {
    return [
      { label: t('VIEWPORT_Editor_Frame_Selection'), disabled: !shown?.maps, onselect: () => frame('Selection') },
      { label: t('VIEWPORT_Editor_Frame_Active'), disabled: !shown?.active, onselect: () => frame('Active') },
      { label: t('VIEWPORT_Editor_Frame_All'), disabled: !shown?.maps, onselect: () => frame('All') },
      { label: t('VIEWPORT_Editor_Reload'), onselect: scene.refresh },
    ]
  }
</script>

{#if scene.id === undefined}
  <ViewportStatus {scene} />
{:else}
  {#key scene.id}
    <Viewport
      settings={scene.settings}
      viewport={scene.id}
      look={active ? walker.look : undefined}
      menus={{ first: actions, filters, settings: () => controlMenu('map', settings.value?.Developer_Enable_Tools) }}
      onended={scene.reopen}
    >
      {#snippet quick()}
        <IconButton
          plain
          icon="Crosshairs"
          label={t('VIEWPORT_Editor_Frame_Selection')}
          disabled={!shown?.maps}
          onclick={() => frame('Selection')}
        />
        <IconButton
          plain
          icon="Expand"
          label={t('VIEWPORT_Editor_Frame_All')}
          disabled={!shown?.maps}
          onclick={() => frame('All')}
        />
        <IconButton plain icon="Refresh" label={t('VIEWPORT_Editor_Reload')} onclick={scene.refresh} />
        {#each buttons as button (button.key)}
          <IconButton
            plain
            icon={button.icon}
            label={button.label}
            tip={button.tip}
            pressed={button.checked}
            disabled={button.disabled}
            onclick={button.onselect}
          />
        {/each}
      {/snippet}
      {#snippet lines()}
        {#if shown?.active && settings.value?.Viewport_DisplayActiveMap}<p>{shown.active}</p>{/if}
        {#if settings.value?.Viewport_DisplayRotationIncrement}
          <p>{t('VIEWPORT_Menubar_Toggle_Rotation_Increment')} {increment(settings.value, rotation)}°</p>
        {/if}
        {#if settings.value?.Viewport_DisplayTranslationIncrement}
          <p>{t('VIEWPORT_Menubar_Toggle_Translation_Increment')} {increment(settings.value, position)}</p>
        {/if}
        {#if shown?.maps}
          <p>{t('VIEWPORT_Editor_Map_Count', shown.visible, shown.objects)}</p>
          {#if settings.value?.Viewport_Display_Profiling}<p>{t('VIEWPORT_Editor_Map_Meshes', shown.meshes)}</p>{/if}
        {/if}
      {/snippet}
      {#snippet children(picture)}
        {#if recorder?.armed}
          <div class="recorder" role="status">
            {#if recorder.status.mode === 'Recording'}
              <span class="dot"></span>
              {t('MAP_CameraRecord_Overlay_Recording', recorder.status.seconds.toFixed(1), recorder.key)}
            {:else if recorder.status.mode === 'Unsaved'}
              {t('MAP_CameraRecord_Unsaved')}
            {:else}
              {t('MAP_CameraRecord_Overlay_Ready', recorder.key)}
            {/if}
          </div>
        {/if}
        {#if walking}
          <WalkOverlay
            {walking}
            crosshair={settings.value?.MapEditor_FirstPerson_Crosshair ?? true}
            surface={settings.value?.MapEditor_FirstPerson_Show_Surface ?? true}
          />
        {/if}
        {#if !hideHelpers && shown?.labels.length}<Labels {picture} labels={shown.labels} />{/if}
        {#if !hideHelpers && settings.value?.DisplayCompass}<Compass cfg={settings.value} {picture} />{/if}
        {#if !hideHelpers && settings.value?.QuickView_DisplayTooltip}<Quick />{/if}
        {#if !hideHelpers && settings.value?.MapEditor_Ruler_Show_Label && guide.value?.ruler}
          <Distance label={guide.value.ruler} {picture} color={settings.value.MapEditor_Ruler_Color} />
        {/if}
        {#if !hideHelpers && settings.value?.MapEditor_Region_Icons && scene.id !== undefined}
          <RegionIcons viewport={scene.id} {picture} color={iconColor} />
        {/if}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />{/if}
        {#if navigation.error}<ErrorPanel
            error={navigation.error}
            compact
            onretry={() => nav.retry(navigation.refresh)}
          />{/if}
        {#if forbidden.error}<ErrorPanel error={forbidden.error} compact onretry={forbidden.refresh} />{/if}
        {#if groups.error}<ErrorPanel error={groups.error} compact onretry={groups.refresh} />{/if}
        {#if overlays.error}<ErrorPanel error={overlays.error} compact onretry={overlays.refresh} />{/if}
        {#if effects.error}<ErrorPanel error={effects.error} compact onretry={effects.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<Dressing bind:open={dressing} />
{#if settings.value}
  <Dialog bind:open={appearance} title={t('VIEWPORT_Region_Icons_Settings')} width={26}>
    <div class="icon-settings">
      <span>{t('VIEWPORT_Region_Icons_Distance')}</span>
      <RangeField
        label={t('VIEWPORT_Region_Icons_Distance')}
        value={settings.value.MapEditor_Region_Icon_Max_Distance}
        range={{ min: 10, max: 5000, relative: true, perUnit: 1 }}
        onchange={(distance) => run(settings.change({ MapEditor_Region_Icon_Max_Distance: distance }))}
      />
      <span>{t('VIEWPORT_Region_Icons_Color')}</span>
      <ColorField
        label={t('VIEWPORT_Region_Icons_Color')}
        value={iconColor}
        oncommit={({ r, g, b }) =>
          run(settings.change({ MapEditor_Region_Icon_Color: { X: r * 255, Y: g * 255, Z: b * 255 } }))}
      />
    </div>
  </Dialog>
{/if}

<style>
  .icon-settings {
    display: grid;
    align-items: center;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.75rem;
  }
  .recorder {
    position: absolute;
    left: 0.75rem;
    bottom: 1.5rem;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.25rem 0.5rem;
    background: rgb(0 0 0 / 65%);
    color: white;
    border-radius: 0.25rem;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .dot {
    width: 0.7rem;
    height: 0.7rem;
    background: #ff4242;
    border-radius: 50%;
    animation: blink 1s steps(2) infinite;
  }
  @keyframes blink {
    to {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot {
      animation: none;
    }
  }
</style>
