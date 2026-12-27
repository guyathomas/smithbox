<!-- The world map with the maps over it, and the editor of the map information (`WorldMapTool.cs`). -->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { onAnyEvent, resource, useProject } from '$lib/api'
  import { Alias, EmptyState, ErrorPanel, HelpButton, latest, Menu, t, type MenuItem } from '$lib/kit'
  import { defineShortcuts, Job, keyText, report, saveWith, useView } from '$lib/shell'
  import type { MapInfoSpot, MapInfoState, WorldMapTile } from '../../../bindings/ed-maptools/world_map'
  import Canvas from './Canvas.svelte'
  import { fromInfo, gridOf, isInside, PIXELS, toInfo, type Camera, type Point } from './geometry'
  import InfoPanel from './InfoPanel.svelte'
  import MapsPanel from './MapsPanel.svelte'
  import { colorsOf, InfoPictures } from './squares.svelte'
  import { isPress, mouseText, NONE, stateOf, useSettings, watchMouse, type Stroke } from './state.svelte'

  const api = useProject()
  const view = useView()
  const form = stateOf(api.id, view.view)
  const settings = useSettings()
  watchMouse()

  const sources = resource(() => api.call('map/world-map/sources'))
  const source = $derived(sources.value?.find((known) => known.source === form.source) ?? sources.value?.[0])
  const area = $derived(source?.area ?? null)
  /** Only Elden Ring has map information. */
  const hasInfo = $derived(sources.value?.some((known) => known.area) ?? false)
  const isInfo = $derived(form.mode === 'info' && hasInfo)

  const underground = $derived(settings.values?.WorldMapDisplayUnderground ?? false)
  const image = resource(() =>
    source
      ? api.startTask('map/world-map/image', { source: source.source, underground }).done
      : Promise.resolve(undefined),
  )
  const maps = resource(
    () => (source ? api.call('map/world-map/tiles', { source: source.source }) : Promise.resolve([])),
    { outdated: (event) => event.kind === 'files-changed' && event.project === api.id },
  )

  // The maps
  let at = $state.raw<Point>()
  const isPickable = (map: WorldMapTile) => map.isOfSource || !settings.values?.WorldMapFilter_RestrictBySource
  const hovered = $derived(
    at && !isInfo ? (maps.value?.filter((map) => isPickable(map) && isInside(map, at!)) ?? []) : [],
  )
  const kinds = ['Small', 'Medium', 'Large'] as const
  const shownMaps = $derived.by(() => {
    const values = settings.values
    if (!values?.WorldMapDisplayTiles) return []
    const shown = {
      Small: values.WorldMapDisplaySmallTiles,
      Medium: values.WorldMapDisplayMediumTiles,
      Large: values.WorldMapDisplayLargeTiles,
    }
    return maps.value?.filter((map) => shown[map.kind]) ?? []
  })
  const overMaps = $derived.by(() => {
    const [shown, under, selected] = [shownMaps, new Set(hovered.map(({ name }) => name)), new Set(form.selected)]
    return (context: CanvasRenderingContext2D, { x, y, zoom }: Camera) => {
      context.lineWidth = 2
      context.fillStyle = 'rgb(255 255 0 / 5%)'
      for (const map of shown) {
        const box = [x + map.x * zoom, y + map.y * zoom, map.size * zoom, map.size * zoom] as const
        context.fillRect(...box)
        const color = under.has(map.name) ? '0 255 0' : selected.has(map.name) ? '255 0 0' : '255 255 0'
        context.strokeStyle = `rgb(${color} / 50%)`
        context.strokeRect(...box)
      }
    }
  })

  // The map information. What is shown changes only when the pixels are there too, so that a stroke doesn't blink
  let info = $state.raw<MapInfoState>()
  const pictures = new InfoPictures(api)
  const opening = new Job<null>()
  let isOpened = false
  let round = 0
  async function readInfo() {
    if (!isInfo || !area) return
    const mine = ++round
    const layer = form.layer
    const next = await api.call('map/map-info/state', { area })
    if (!next.isOpen && !isOpened) {
      isOpened = true
      info = next
      const failure = await opening.run((options) => api.startTask('map/map-info/open', null, options))
      if (failure) throw failure
      return readInfo()
    }
    await pictures.read(
      next.tiles.map((tile) => tile.stamp),
      layer,
    )
    if (mine === round) info = next
  }
  $effect(() => {
    void [isInfo, area, form.layer]
    untrack(() => readInfo().catch(report))
  })
  onDestroy(
    onAnyEvent((event) => {
      if ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === api.id)
        readInfo().catch(report)
    }),
  )
  const palette = resource(
    () => (isInfo && area ? api.call('map/map-info/palette', { area, layer: form.layer }) : Promise.resolve(undefined)),
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )

  const colors = $derived(
    colorsOf(palette.value ?? [], {
      opacity: settings.values?.MapInfo_Opacity ?? 0.5,
      selected: settings.values?.MapInfo_HighlightSelected ? form.value : undefined,
      none: NONE,
    }),
  )
  const tiles = $derived.by(() => {
    if (!isInfo || !info) return []
    const look = colors.join()
    return info.tiles.map((tile) => ({
      ...tile,
      picture: pictures.get(tile.name, tile.stamp, form.layer, colors, look),
    }))
  })
  const grid = $derived(tiles[0] && gridOf(tiles[0]))
  /** Those that aren't in the files yet, the last being the one that is painted. */
  let strokes = $state.raw<Stroke[]>([])
  let current: Stroke | undefined
  const brush = $derived(settings.values?.MapInfo_BrushSize ?? 1)

  const overInfo = $derived.by(() => {
    const [shown, lines, layer, palettes] = [tiles, strokes, form.layer, palette.value]
    const [outlined, on] = [settings.values?.MapInfo_ShowTileOutlines, grid]
    const [circle, opacity] = [form.tool === 'Brush' ? at : undefined, settings.values?.MapInfo_Opacity ?? 0.5]
    return (context: CanvasRenderingContext2D, { x, y, zoom }: Camera) => {
      for (const tile of shown) {
        const box = [x + tile.x * zoom, y + tile.y * zoom, tile.size * zoom, tile.size * zoom] as const
        // Each pixel is a value: there is nothing between two of them
        context.imageSmoothingEnabled = box[2] < PIXELS
        if (tile.picture) context.drawImage(tile.picture, ...box)
        if (!outlined) continue
        context.lineWidth = 1
        context.strokeStyle = tile.isUnsaved ? '#ffb347' : 'rgb(255 255 255 / 35%)'
        context.strokeRect(...box)
      }
      if (!on) return
      const width = (on.size / PIXELS) * zoom
      context.lineCap = context.lineJoin = 'round'
      for (const stroke of lines) {
        if (stroke.layer !== layer) continue
        const color = palettes?.find((row) => row.id === stroke.value)?.color ?? [255, 255, 255]
        context.strokeStyle = `rgb(${color.join(' ')} / ${opacity})`
        context.lineWidth = Math.max(stroke.size * width, 1)
        context.beginPath()
        const [first, ...others] = stroke.points.map((point) => fromInfo(on, point))
        context.moveTo(x + first![0] * zoom, y + first![1] * zoom)
        for (const [px, py] of others.length ? others : [first!]) context.lineTo(x + px * zoom, y + py * zoom)
        context.stroke()
      }
      if (circle) {
        context.lineWidth = 1
        context.strokeStyle = 'rgb(255 255 255 / 80%)'
        context.beginPath()
        context.arc(x + circle[0] * zoom, y + circle[1] * zoom, Math.max((brush / 2) * width, 1), 0, Math.PI * 2)
        context.stroke()
      }
    }
  })

  let spot = $state.raw<MapInfoSpot>()
  const reading = latest(async (area: string, x: number, y: number) => {
    try {
      spot = await api.call('map/map-info/at', { area, x, y })
    } catch (error) {
      report(error)
    }
  })
  let pixel: Point | undefined
  function hover(next: Point | undefined) {
    at = next
    if (!next || !isInfo || !area || !grid || current) {
      reading.clear()
      spot = pixel = undefined
      return
    }
    const [x, y] = toInfo(grid, next).map(Math.floor) as Point
    if (pixel?.[0] === x && pixel[1] === y) return
    pixel = [x, y]
    reading.call(area, x, y)
  }

  function press(place: Point, event: PointerEvent): boolean {
    if (!isInfo) {
      if (isPress('MapEditor_Select_Map_In_World_Map', event)) pickMaps(place)
      return false
    }
    if (!grid || !area) return false
    const point = toInfo(grid, place)
    const isPaint = isPress('MapEditor_Map_Information_Paint', event)
    if (isPress('MapEditor_Map_Information_Pick', event) || (isPaint && form.tool === 'Pick'))
      pickValue(area, point).catch(report)
    else if (isPaint && form.tool === 'Fill') fill(area, point).catch(report)
    else if (isPaint) {
      current = { layer: form.layer, size: brush, value: form.value, points: [point] }
      strokes = [...strokes, current]
      return true
    }
    return false
  }
  function pickMaps(place: Point) {
    const found = maps.value?.filter((map) => isPickable(map) && isInside(map, place)) ?? []
    // Where there is none, the last ones stay
    if (!found.length) return
    found.sort((a, b) => kinds.indexOf(a.kind) - kinds.indexOf(b.kind))
    form.selected = [...new Set(found.map(({ name }) => name))]
  }
  async function pickValue(area: string, [x, y]: Point) {
    const found = await api.call('map/map-info/at', { area, x: Math.floor(x), y: Math.floor(y) })
    const value = found.layers.find(({ layer }) => layer === form.layer)?.value
    if (value !== null && value !== undefined) form.value = value
  }
  async function fill(area: string, [x, y]: Point) {
    const place = { x: Math.floor(x), y: Math.floor(y) }
    await api.call('map/map-info/fill', { area, layer: form.layer, value: form.value, ...place })
  }
  function draw(places: Point[]) {
    if (!current || !grid) return
    const on = grid
    current.points.push(...places.map((place) => toInfo(on, place)))
    strokes = [...strokes]
  }
  async function endStroke() {
    const stroke = current
    current = undefined
    if (!stroke || !area) return
    try {
      await api.call('map/map-info/paint', { area, ...stroke })
      await readInfo()
    } catch (error) {
      report(error)
    }
    strokes = strokes.filter((other) => other !== stroke)
  }

  // Undo is about the map information while that is what is painted
  const step = (name: 'edit/undo' | 'edit/redo') => () => {
    if (!isInfo || !info?.isOpen) return false
    if (current) return
    return api.call(name, info.history)
  }
  const [undo, redo] = [step('edit/undo'), step('edit/redo')]
  const save = () => (isInfo && info?.isOpen ? saveWith(api.id, () => api.startTask('map/map-info/save').done) : false)
  function reset() {
    form.zoom = undefined
    form.camera = undefined
  }
  const context = 'map/world-map'
  defineShortcuts([
    { id: 'MapEditor_Reset_World_Map_Zoom_Level', context, run: reset },
    { id: 'Undo', context, run: undo },
    { id: 'Undo_Repeat', context, repeat: true, run: undo },
    { id: 'Redo', context, run: redo },
    { id: 'Redo_Repeat', context, repeat: true, run: redo },
    { id: 'Save', context, run: save },
  ])

  const menu = (): MenuItem[] => [
    {
      label: t('MAP_MapInfo_Mode'),
      items: [
        {
          label: t('MAP_MapInfo_Mode_World_Map'),
          tip: t('MAP_MapInfo_Mode_World_Map_TT'),
          checked: !isInfo,
          onselect: () => (form.mode = 'map'),
        },
        {
          label: t('MAP_MapInfo_Mode_Editor'),
          tip: t('MAP_MapInfo_Mode_Editor_TT'),
          checked: isInfo,
          disabled: hasInfo ? false : t('MAP_MapInfo_Not_Supported'),
          onselect: () => (form.mode = 'info'),
        },
      ],
    },
    {
      label: t('MAP_MapInfo_Map_Source'),
      items: (sources.value ?? []).map((known) => ({
        label: t(known.title),
        tip: t('MAP_MapInfo_Source_TT'),
        checked: known === source,
        onselect: () => {
          form.source = known.source
          form.camera = undefined
          form.selected = []
        },
      })),
    },
  ]
  const help = $derived([
    ...(isInfo
      ? [
          t('MAP_MapInfo_Controls_Paint', mouseText('MapEditor_Map_Information_Paint')),
          t('MAP_MapInfo_Controls_Pick', mouseText('MapEditor_Map_Information_Pick')),
          t('MAP_MapInfo_Controls_Drag', mouseText('MapEditor_Map_Information_Pan')),
          t('MAP_MapInfo_Controls_Undo', keyText('Undo') ?? '', keyText('Redo') ?? '', keyText('Save') ?? ''),
        ]
      : [
          t('MAP_MapInfo_Controls_Drag', mouseText('MapEditor_World_Map_Drag_Start')),
          t('MAP_MapInfo_Controls_Select', mouseText('MapEditor_Select_Map_In_World_Map')),
        ]),
    t('MAP_MapInfo_Controls_Zoom'),
    t('MAP_MapInfo_Controls_Reset_Zoom', keyText('MapEditor_Reset_World_Map_Zoom_Level') ?? ''),
  ])
</script>

{#snippet mapTip()}
  {#each hovered as map (map.name)}
    <div>
      {map.name}{#if map.alias}{' '}<Alias text={map.alias} />{/if}
    </div>
  {/each}
{/snippet}
{#snippet infoTip()}
  <div>{spot?.text}</div>
  {#each spot?.layers as { layer, text } (layer)}
    <div class={{ current: layer === form.layer }}>
      {t(info?.layers.find((known) => known.layer === layer)?.title ?? layer)}: {text}
    </div>
  {/each}
{/snippet}

{#if sources.error}
  <ErrorPanel error={sources.error} onretry={() => sources.refresh()} />
{:else if sources.value && !source}
  <EmptyState title={t('MAPWLD_Unsupported')} />
{:else if source}
  <div class="bar">
    <Menu icon="Cogs" plain label={t('MAPWLD_Options')} items={menu} />
    <HelpButton title={t('MAP_MapInfo_Controls')} texts={help} />
    <span class="kit-cut">
      {t(isInfo ? 'MAP_MapInfo_Mode_Editor' : 'MAP_MapInfo_Mode_World_Map')}: {t(source.title)}
    </span>
  </div>
  <div class="page">
    <div class={['side', { wide: isInfo }]}>
      {#if isInfo}
        <InfoPanel {form} {info} {area} palette={palette.value} {settings} {undo} {redo} />
      {:else}
        <MapsPanel
          {form}
          view={view.view}
          maps={maps.value ?? []}
          {settings}
          hasUnderground={image.value?.hasUnderground ?? false}
          hasVariants={!hasInfo}
        />
      {/if}
    </div>
    <Canvas
      label={t('MAP_MapInfo_Window_Title')}
      {form}
      image={image.value}
      over={isInfo ? overInfo : overMaps}
      isDrag={(event) => isPress(isInfo ? 'MapEditor_Map_Information_Pan' : 'MapEditor_World_Map_Drag_Start', event)}
      ondown={press}
      onmove={draw}
      onup={endStroke}
      onhover={hover}
      tip={isInfo ? (spot ? infoTip : undefined) : hovered.length ? mapTip : undefined}
    >
      {#if image.error}
        <p class="note">{t('MAP_WorldMapTiles_Load_Error', image.error.message)}</p>
      {:else if !image.value}
        <p class="note" role="status">{t('MAP_WorldMapTiles_Loading')}</p>
      {/if}
    </Canvas>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    flex: none;
    gap: 0.3rem;
    align-items: center;
    padding: 0.2rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .page {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.4rem;
    overflow: auto;
    width: 17rem;
    min-width: 8rem;
    max-width: 70%;
    padding: 0.5rem;
    border-right: 1px solid var(--kit-line);
    resize: horizontal;
  }

  .wide {
    width: 21rem;
  }

  .note {
    position: absolute;
    inset: 0.75rem auto auto 0.75rem;
    margin: 0;
  }

  .current {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
