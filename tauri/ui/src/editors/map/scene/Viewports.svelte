<!-- The maps of a view in 3D, in one viewport or several (`MapViewportView.cs`, `MapViewportHandler.cs`). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { resource } from '$lib/api'
  import {
    EmptyState,
    ErrorPanel,
    IconButton,
    MenuList,
    pointAnchor,
    Popup,
    t,
    type Anchor,
    type MenuItem,
  } from '$lib/kit'
  import { defineMenus, settingsOf, shell } from '$lib/shell'
  import { Viewport, type EditorMenus } from '$lib/viewport/panels'
  import type { PresetView } from '../../../bindings/ed-map/scene'
  import { item } from '../ui/menus'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import { isPress, watchMouse } from '../world-map/state.svelte'
  import { filterKeys, filtersOf, type Filter } from './filters'

  const { api, view, shared } = useMaps()
  const settings = settingsOf(filterKeys)
  const filters = $derived(filtersOf(shell.gameOf(api.id)))
  watchMouse()

  /** A place in the grid, with the viewport that is there now. */
  interface Seat {
    key: number
    viewport?: number
    failure?: unknown
  }
  let seats = $state<Seat[]>([])
  let last = 0
  let isGone = false
  const active = $derived(seats.find(({ key }) => key === shared.scenes[view.view]?.key))

  function activate(seat: Seat | undefined) {
    shared.scenes[view.view] = seat && { key: seat.key, viewport: seat.viewport }
  }
  const close = (viewport: number) => run(api.startTask('map/viewport/close', { viewport }).done)

  async function open(key: number) {
    const seat = () => seats.find((seat) => seat.key === key)
    const before = seat()
    if (before) before.failure = undefined
    try {
      const viewport = await api.startTask('map/viewport/open', { view: view.view }).done
      const now = seat()
      // It was closed meanwhile
      if (isGone || !now) return void close(viewport)
      now.viewport = viewport
      if (shared.scenes[view.view]?.key === key) activate(now)
      return viewport
    } catch (error) {
      const now = seat()
      if (now) now.failure = error
      return undefined
    }
  }
  function add() {
    const key = ++last
    seats.push({ key })
    return key
  }
  function addOne() {
    const key = add()
    activate(seats.at(-1))
    void open(key)
  }
  async function addAxisViews() {
    const other = active?.viewport
    if (other === undefined) return
    const views: PresetView[] = ['Top', 'Front', 'Right']
    const added = views.map((preset) => ({ preset, key: add() }))
    for (const { preset, key } of added) {
      const viewport = await open(key)
      if (viewport !== undefined) await api.call('map/viewport/look-as', { viewport, other, view: preset })
    }
  }
  function remove(seat: Seat) {
    seats = seats.filter(({ key }) => key !== seat.key)
    activate(seats.at(-1))
    if (seat.viewport !== undefined) close(seat.viewport)
  }
  /** Another one is opened: it ended with its graphics card, and there can be another. */
  function ended(seat: Seat) {
    seat.viewport = undefined
    if (seat.key === active?.key) activate(seat)
    void open(seat.key)
  }
  onMount(() => {
    addOne()
    return () => {
      isGone = true
      activate(undefined)
      for (const { viewport } of seats) if (viewport !== undefined) close(viewport)
    }
  })

  const isShown = ({ key }: Filter) => settings.values[key] ?? true
  const toggle = (filter: Filter) => settings.set({ [filter.key]: !isShown(filter) })
  const regions = resource(() => api.call('map/regions/types', { view: view.view }), {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const showRegions = (type: string | null, isVisible: boolean) =>
    run(api.call('map/regions/show', { view: view.view, type, isVisible }))
  const menus: EditorMenus = {
    filters: () => [
      {
        label: t('MAP_Filter_Header'),
        items: filters.map((filter) => ({
          label: t(`${filter.name}_Title`),
          tip: t(`${filter.name}_TT`),
          checked: isShown(filter),
          onselect: () => toggle(filter),
        })),
      },
      {
        label: t('MAP_Filter_Header_Region_Visibility'),
        disabled: !regions.value?.length,
        items: [
          item('MAP_Filters_Common_Toggle_Region_Visibility_ON', () => showRegions(null, true), {
            tip: t('MAP_Filters_Common_Toggle_Region_Visibility_ON_TT'),
          }),
          item('MAP_Filters_Common_Toggle_Region_Visibility_OFF', () => showRegions(null, false), {
            tip: t('MAP_Filters_Common_Toggle_Region_Visibility_OFF_TT'),
          }),
          '-',
          ...(regions.value ?? []).map(({ type, name, isVisible }) => ({
            label: name,
            tip: t('MAP_Filters_Specific_Toggle_TT', name),
            checked: isVisible,
            onselect: () => showRegions(type, !isVisible),
          })),
        ],
      },
    ],
  }
  defineMenus({
    editor: 'map',
    view: () => [
      '-',
      item('EDITOR_Add_Viewport', addOne),
      item('EDITOR_Add_Axis_Viewports', () => run(addAxisViews()), {
        tip: t('EDITOR_Add_Axis_Viewports_TT'),
        disabled: active?.viewport === undefined,
      }),
      item('EDITOR_Close_Viewport', () => active && remove(active), { disabled: seats.length < 2 || !active }),
    ],
  })

  const shown = resource(async () => (await api.call('map/views')).find((one) => one.view === view.view)?.map ?? null, {
    outdated: (event) => isOf(event, api.id, view.view),
  })
  const emptyMenu = (viewport: number): MenuItem[] => [
    ...(shared.menus[view.view]?.empty() ?? []),
    '-',
    item('MAP_Viewport_Context_Frame_Map', () => run(api.call('map/viewport/frame-map', { viewport })), {
      tip: t('MAP_Viewport_Context_Frame_Map_TT'),
      disabled: !shown.value,
    }),
    item(
      'MAP_Viewport_Context_Show_All',
      () =>
        run(api.call('map/contents/set-visible', { view: view.view, object: null, sameType: false, visible: true })),
      { tip: t('MAP_Viewport_Context_Show_All_TT'), disabled: !shown.value },
    ),
  ]
  let anchor = $state.raw<Anchor>()
  let entries = $state.raw<MenuItem[]>([])
  let isOpen = $state(false)
  async function openMenu(event: PointerEvent, viewport: number) {
    event.preventDefault()
    const { objects } = await api.call('map/selection', { view: view.view })
    entries = objects.length ? ((await shared.menus[view.view]?.object()) ?? []) : emptyMenu(viewport)
    anchor = pointAnchor(event.clientX, event.clientY)
    isOpen = entries.length > 0
  }
  function press(event: PointerEvent, seat: Seat) {
    activate(seat)
    const isInPicture = event.target instanceof HTMLCanvasElement
    if (isInPicture && seat.viewport !== undefined && isPress('MapEditor_Display_Viewport_Context_Menu', event)) {
      run(openMenu(event, seat.viewport))
    }
  }
</script>

{#snippet quick()}
  {#each filters as filter (filter.key)}
    <IconButton
      icon={filter.icon}
      label={t(`${filter.name}_Title`)}
      tip={t(`${filter.name}_TT`)}
      pressed={isShown(filter)}
      plain
      onclick={() => toggle(filter)}
    />
  {/each}
{/snippet}

<div class="grid" style:--columns={Math.ceil(Math.sqrt(seats.length))}>
  {#each seats as seat (seat.key)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class={['seat', { active: seats.length > 1 && seat.key === active?.key }]}
      onpointerdowncapture={(event) => press(event, seat)}
      onfocusin={() => activate(seat)}
    >
      {#if seat.failure}
        <ErrorPanel error={seat.failure} onretry={() => void open(seat.key)} />
      {:else if seat.viewport === undefined}
        <EmptyState title={t('KIT_Loading')} />
      {:else}
        <Viewport viewport={seat.viewport} {menus} {quick} onended={() => ended(seat)} />
      {/if}
    </div>
  {/each}
</div>
<Popup bind:open={isOpen} {anchor}>
  <MenuList items={entries} label={t('VIEWPORT_Window_Name')} onclose={() => (isOpen = false)} />
</Popup>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: 2px;
    width: 100%;
    height: 100%;
  }

  .seat {
    min-width: 0;
    min-height: 0;
    outline: 1px solid transparent;
    outline-offset: -1px;
  }

  .active {
    outline-color: var(--kit-accent);
  }
</style>
