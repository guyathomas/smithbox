<!-- The live model, with its meshes, bones, dummy points and collision. -->
<script lang="ts">
  import { controlMenu } from '$lib/viewport/panels/tools'
  import { resource, useProject } from '$lib/api'
  import { mountTransport } from '$lib/preview/animation.svelte'
  import { ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { openTool, shell, useView } from '$lib/shell'
  import { editorViewport, Labels, Viewport, ViewportStatus } from '$lib/viewport/panels'
  import { collisionColor, rigColor } from '$lib/viewport/panels/colors'
  import type { ModelPicture, ViewportState } from '../../../bindings/ed-model/scene'
  import { isOf, run, sharedOf } from './shared.svelte'

  const api = useProject()
  const view = useView()
  const settings = liveSettings()
  const scene = editorViewport<ModelPicture>({
    api,
    settings,
    materials: true,
    open: () => api.startTask('model/viewport/open', { view: view.view }).done,
    draw: (viewport, reload) => api.startTask('model/viewport/sync', { viewport, reload }).done,
    outdated: (event, last) => {
      if (isOf(event, api.id, view.view)) return true
      if (event.kind === 'settings-changed') {
        if (!event.keys.length) return 'reload'
        if (
          event.keys.some(
            (key) =>
              key === 'NodeMeshSize' ||
              key === 'DummyMeshSize' ||
              key.startsWith('ModelEditor_TextureLoad_') ||
              key === 'ModelEditor_ModelLoad_Parts' ||
              key === 'Viewport_Enable_Model_Masks' ||
              (key.startsWith('GFX_') && !rigColor(key)) ||
              (key.startsWith('Viewport_Collision_') && !collisionColor(key)) ||
              key === 'Viewport_Enable_Texturing',
          )
        )
          return 'reload'
        return event.keys.some(
          (key) =>
            rigColor(key) ||
            collisionColor(key) ||
            key.startsWith('ModelEditor_') ||
            key.startsWith('Viewport_Map_') ||
            key.startsWith('Viewport_GI_') ||
            key.startsWith('Viewport_Environment_') ||
            key === 'Viewport_Render_Mode',
        )
      }
      return (
        event.kind === 'doc-changed' &&
        event.project === api.id &&
        (!last ||
          (last.doc !== null && event.docs.includes(last.doc)) ||
          last.previewParams?.some((doc) => event.docs.includes(doc)))
      )
    },
  })
  const shown = $derived(scene.picture)
  $effect(() => {
    const id = scene.id
    if (id === undefined) return
    const { viewports } = sharedOf(api.id)
    const key = view.view
    viewports[key] = { id, refresh: scene.refresh }
    return () => {
      if (viewports[key]?.id === id) delete viewports[key]
    }
  })
  const animation = mountTransport(
    api,
    () => scene.id,
    () => scene.picture,
  )
  // A gizmo preview moves markers without editing the document until release.
  let dragging = $state(false)
  function trackDrag(event: PointerEvent) {
    if (view.current && event.button === 0 && event.target instanceof HTMLCanvasElement) dragging = true
  }
  function endDrag() {
    dragging = false
  }
  let moving = $state.raw<ModelPicture['labels']>()
  $effect(() => {
    const id = scene.id
    moving = undefined
    if (id === undefined || !shown?.labels.length) return
    const running = shown.spinning || animation.player?.moving || (dragging && view.current)
    if (!running && !animation.player?.current) return
    let disposed = false
    let busy = false
    let timer: number | undefined
    const refresh = async () => {
      if (busy || document.hidden) return
      busy = true
      try {
        const labels = await api.call('model/viewport/labels', id)
        if (!disposed) moving = labels
      } catch {
        // A released viewport will stop this timer on the next effect.
        window.clearInterval(timer)
      } finally {
        busy = false
      }
    }
    if (running) timer = window.setInterval(refresh, 33)
    else void refresh()
    return () => {
      disposed = true
      window.clearInterval(timer)
    }
  })

  const kinds = resource(
    async () => (scene.id === undefined ? undefined : api.call('model/viewport/state', scene.id)),
    {
      outdated: (event) =>
        event.kind === 'settings-changed' && (!event.keys.length || event.keys.includes('ModelEditor_ViewMeshes')),
    },
  )
  let visible = $derived(kinds.value ?? { meshes: true, collision: true })
  let changing = $state(false)
  async function toggle(key: keyof ViewportState) {
    const viewport = scene.id
    if (viewport === undefined || changing || !kinds.value || kinds.loading) return
    const before = visible
    const next = { ...before, [key]: !before[key] }
    visible = next
    changing = true
    try {
      await api.call('model/viewport/show', { viewport, shown: next })
      if (scene.id === viewport && !before.meshes && next.meshes && shown?.doc && !shown.meshes) scene.refresh()
    } catch (error) {
      if (scene.id === viewport) visible = before
      throw error
    } finally {
      changing = false
    }
  }

  const filterKeys = {
    Mesh: 'meshes',
    DummyPoly: 'ModelEditor_DisplayDummies',
    DummyPoly_Labels: 'ModelEditor_DisplayDummyLabels',
    Bone: 'ModelEditor_DisplayNodes',
    Bone_Labels: 'ModelEditor_DisplayNodeLabels',
    Collision: 'collision',
    EdgePoints: 'ModelEditor_DisplayEdgePoints',
    Labels_Selected_Only: 'ModelEditor_Labels_Selected_Only',
  } as const
  const quickFilters = [
    ['Mesh', 'Cube'],
    ['DummyPoly', 'Star'],
    ['Bone', 'Sun'],
    ['Collision', 'SocialHome'],
    ['EdgePoints', 'Hubzilla'],
  ] as const

  // Only Sekiro uses the EDGE points editor.
  const supported = (name: string) => name !== 'EdgePoints' || shell.gameOf(api.id) === 7

  function filter(text: string, key: (typeof filterKeys)[keyof typeof filterKeys]) {
    const local = key === 'meshes' || key === 'collision'
    return {
      label: t(`MODEL_Framework_Filter_${text}`),
      tip: t(`MODEL_Framework_Filter_${text}_TT`),
      checked: local ? visible[key] : (settings.value?.[key] ?? false),
      disabled: local ? changing || !kinds.value || kinds.loading : !settings.value,
      onselect: () => run(local ? toggle(key) : settings.change({ [key]: !settings.value?.[key] })),
    }
  }
  function filters(): MenuItem[] {
    const items = Object.entries(filterKeys)
      .filter(([name]) => supported(name))
      .map(([text, key]) => filter(text, key))
    return [{ label: t('MODEL_Framework_Filters_Header'), items }]
  }

  function frame(selection: boolean) {
    if (scene.id !== undefined) run(api.call('model/viewport/frame', { viewport: scene.id, selection }))
  }
  function rotate(axis?: number) {
    const change = axis === undefined ? { kind: 'reset' as const } : { kind: 'quick' as const, axis }
    run(api.call('model/viewport/set-turntable', { view: view.view, change }))
  }
  function actions(): MenuItem[] {
    return [
      { label: t('VIEWPORT_Editor_Frame_Selection'), disabled: !shown?.doc, onselect: () => frame(true) },
      { label: t('VIEWPORT_Editor_Frame_All'), disabled: !shown?.doc, onselect: () => frame(false) },
      {
        label: t('MODEL_DisplayRotation_Header'),
        disabled: !shown?.doc,
        items: [
          {
            label: t('MODEL_ToolWindow_View_Toggle_Display_Rotation'),
            onselect: () => {
              openTool('model/display-rotation')
            },
          },
          ...['X', 'Y', 'Z'].map((axis, i) => ({
            label: t(`MODEL_DisplayRotation_Quick_${axis}`),
            onselect: () => rotate(i),
          })),
          { label: t('MODEL_DisplayRotation_Reset'), onselect: () => rotate() },
        ],
      },
      { label: t('MODEL_Editor_Viewport_Refresh'), onselect: scene.refresh },
    ]
  }
</script>

<svelte:window onpointerdown={trackDrag} onpointerup={endDrag} onpointercancel={endDrag} onblur={endDrag} />

{#if scene.id === undefined}
  <ViewportStatus {scene} />
{:else}
  {#key scene.id}
    <Viewport
      settings={scene.settings}
      viewport={scene.id}
      menus={{ first: actions, filters, settings: () => controlMenu('model', settings.value?.Developer_Enable_Tools) }}
      onended={scene.reopen}
    >
      {#snippet quick()}
        {#each quickFilters.filter(([key]) => supported(key)) as [name, icon] (name)}
          {const item = $derived(filter(name, filterKeys[name]))}
          <IconButton
            plain
            {icon}
            label={item.label}
            tip={item.tip}
            pressed={item.checked}
            disabled={item.disabled}
            onclick={item.onselect}
          />
        {/each}
        <IconButton
          plain
          icon="Crosshairs"
          label={t('VIEWPORT_Editor_Frame_Selection')}
          disabled={!shown?.doc}
          onclick={() => frame(true)}
        />
        <IconButton
          plain
          icon="Expand"
          label={t('VIEWPORT_Editor_Frame_All')}
          disabled={!shown?.doc}
          onclick={() => frame(false)}
        />
        <IconButton plain icon="Refresh" label={t('MODEL_Editor_Viewport_Refresh')} onclick={scene.refresh} />
      {/snippet}
      {#snippet lines()}
        {#if shown?.doc && visible.meshes}
          <p>
            {t('VIEWPORT_Editor_Triangles', shown.meshes, shown.triangles)}
            {#if shown.characterParts}
              · {t('PREVIEW_Equipment_Count', shown.characterParts)}{/if}
          </p>
        {/if}
      {/snippet}
      {#snippet children(picture)}
        {#if shown?.labels.length}
          <Labels {picture} labels={moving ?? shown.labels} scale={shown.labelScale} colors={scene.settings.value} />
        {/if}
        {#if scene.error}<ErrorPanel error={scene.error} compact onretry={scene.refresh} />{/if}
        {#if kinds.error}<ErrorPanel error={kinds.error} compact onretry={kinds.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}
