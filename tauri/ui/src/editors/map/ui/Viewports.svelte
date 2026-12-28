<!-- A map view can have several cameras. The last canvas used owns the view's tools (MapViewportHandler.cs). -->
<script lang="ts">
  import { onDestroy } from 'svelte'
  import { callApp, resource } from '$lib/api'
  import { MenuList, pointAnchor, Popup, t, type Anchor, type MenuItem } from '$lib/kit'
  import { defineMenus, report } from '$lib/shell'
  import type { PresetView } from '../../../bindings/ed-map/scene'
  import { shortcuts } from '../../maptools/overlays/shared'
  import { item } from './menus'
  import { run, useMaps } from './shared.svelte'
  import Viewport from './Viewport.svelte'

  const { api, view, shared } = useMaps()
  shortcuts(api, () => view.view)

  interface Canvas {
    key: number
    viewport?: number | undefined
    hasMap?: boolean
    axis?: { other: number; view: PresetView }
  }

  let last = 0
  let canvases = $state<Canvas[]>([{ key: 0 }])
  let active = $state(0)
  const current = $derived(canvases.find((canvas) => canvas.key === active))
  let focused = $state<number>()

  // Wait for the backend to route view-level overlays to this canvas before refreshing them.
  $effect(() => {
    const id = current?.viewport
    const owner = view.view
    focused = undefined
    if (id === undefined) return
    let disposed = false
    void api.call('map/viewport/focus', id).then(
      () => {
        if (disposed) return
        focused = id
        shared.activeViewport[owner] = id
      },
      (error) => {
        if (!disposed) report(error)
      },
    )
    return () => {
      disposed = true
      if (shared.activeViewport[owner] === id) delete shared.activeViewport[owner]
    }
  })

  function add() {
    active = ++last
    canvases.push({ key: active })
  }
  function axes() {
    const other = current?.viewport
    if (other === undefined) return
    for (const view of ['Top', 'Front', 'Right'] as const) canvases.push({ key: ++last, axis: { other, view } })
  }
  function remove() {
    if (canvases.length <= 1) return
    canvases = canvases.filter(({ key }) => key !== active)
    active = canvases.at(-1)!.key
  }
  defineMenus({
    editor: 'map',
    view: () => [
      '-',
      item('EDITOR_Add_Viewport', add),
      item('EDITOR_Add_Axis_Viewports', axes, {
        tip: t('EDITOR_Add_Axis_Viewports_TT'),
        disabled: current?.viewport === undefined,
      }),
      item('EDITOR_Close_Viewport', remove, { disabled: canvases.length <= 1 }),
    ],
  })

  const bindings = resource(() => callApp('settings/keybinds'), {
    outdated: (event) => event.kind === 'settings-changed',
  })
  let anchor = $state.raw<Anchor>()
  let entries = $state.raw<MenuItem[]>([])
  let open = $state(false)
  let sequence = 0
  onDestroy(() => {
    sequence++
  })

  async function menu(event: PointerEvent, viewport: number, request: number) {
    const index = view.view
    const { objects, hasOrder } = await api.call('map/selection', { view: index })
    if (sequence !== request || current?.viewport !== viewport || index !== view.view) return
    const menus = shared.viewportMenus.get(index)
    const items: MenuItem[] = objects.length
      ? [
          ...((await menus?.object(hasOrder)) ?? []),
          item('VIEWPORT_Editor_Frame_Selection', () =>
            run(api.call('map/viewport/frame', { viewport, scope: 'Selection' })),
          ),
        ]
      : [
          ...(menus ? [...menus.empty(), '-' as const] : []),
          item(
            'MAP_Viewport_Context_Frame_Map',
            () => run(api.call('map/viewport/frame', { viewport, scope: 'Active' })),
            {
              tip: t('MAP_Viewport_Context_Frame_Map_TT'),
              disabled: !current?.hasMap,
            },
          ),
          item(
            'MAP_Viewport_Context_Show_All',
            () =>
              run(api.call('map/contents/set-visible', { view: index, object: null, sameType: false, visible: true })),
            {
              tip: t('MAP_Viewport_Context_Show_All_TT'),
              disabled: !current?.hasMap,
            },
          ),
        ]
    if (sequence !== request || current?.viewport !== viewport || index !== view.view) return
    entries = items
    anchor = pointAnchor(event.clientX, event.clientY)
    open = true
  }
  function press(event: PointerEvent, canvas: Canvas) {
    active = canvas.key
    sequence++
    if (!(event.target instanceof HTMLCanvasElement) || canvas.viewport === undefined) return
    const binding = bindings.value?.mouse.find((one) => one.id === 'MapEditor_Display_Viewport_Context_Menu')
    if (
      !binding?.bindings.some(
        ({ key, ctrl, shift, alt }) =>
          key === event.button &&
          (!ctrl || event.ctrlKey || event.metaKey) &&
          (!shift || event.shiftKey) &&
          (!alt || event.altKey),
      )
    )
      return
    event.preventDefault()
    run(menu(event, canvas.viewport, sequence))
  }
</script>

<div class="grid" style:--columns={Math.ceil(Math.sqrt(canvases.length))}>
  {#each canvases as canvas (canvas.key)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class={['canvas', { active: canvases.length > 1 && canvas.key === active }]}
      onpointerdowncapture={(event) => press(event, canvas)}
      onfocusin={() => (active = canvas.key)}
    >
      <Viewport
        bind:viewport={canvas.viewport}
        bind:hasMap={canvas.hasMap}
        active={canvas.key === active}
        focused={canvas.viewport !== undefined && canvas.viewport === focused}
        axis={canvas.axis}
      />
    </div>
  {/each}
</div>
<Popup bind:open {anchor}>
  <MenuList items={entries} label={t('VIEWPORT_Window_Name')} onclose={() => (open = false)} />
</Popup>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: 2px;
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  .canvas {
    min-width: 0;
    min-height: 0;
  }
  .active {
    outline: 1px solid var(--kit-accent);
    outline-offset: -1px;
  }
</style>
