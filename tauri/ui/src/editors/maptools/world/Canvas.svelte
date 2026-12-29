<script lang="ts">
  import { onDestroy } from 'svelte'
  import { callApp, resource, useProject } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import type { MousebindId } from '../../../bindings/sb-settings/settings'
  import type { Block, Sheet, TileInfo, Stroke } from '../../../bindings/ed-maptools/world'
  import { Cache } from './cache'
  import {
    clampPan,
    initialZoom,
    zoomAt,
    contains,
    globalPixel,
    imagePoint,
    inBounds,
    levelFor,
    rect,
    slot,
    tilePixel,
    tileRect,
    underCursor,
    type Point,
    type Rect,
    type Overlay,
  } from './geometry'

  type Hover = { tile: TileInfo; pixel: Point; value: number | undefined }
  let {
    sheet,
    fallbackSize,
    map,
    blocks,
    selected,
    shown,
    loaded,
    overlay,
    locked,
    busy,
    select,
    pick,
    paint,
    hover = $bindable(),
    zoom = $bindable(),
    pan = $bindable(),
  }: {
    sheet?: Sheet | null
    fallbackSize: number
    map: string
    blocks: Block[]
    selected: string[]
    shown: boolean[]
    loaded: Set<string>
    overlay?: Overlay
    locked: boolean
    busy: boolean
    select: (names: string[]) => void
    pick: (value: number) => void
    paint: (tool: Stroke['tool']) => void
    hover?: Hover
    zoom: number
    pan: Point
  } = $props()

  const api = useProject()
  const bindings = resource(() => callApp('settings/keybinds'), { outdated: (e) => e.kind === 'settings-changed' })
  function match(e: PointerEvent, id: MousebindId, defaultButton: number) {
    const found = bindings.value?.mouse.find((b) => b.id === id)
    return found
      ? found.bindings.some(
          (b) =>
            b.key === e.button && b.ctrl === (e.ctrlKey || e.metaKey) && b.alt === e.altKey && b.shift === e.shiftKey,
        )
      : e.button === defaultButton
  }

  let canvas: HTMLCanvasElement
  let width = $state(0)
  let height = $state(0)
  let cursor = $state<Point>()
  let revision = $state(0)
  let pending = $state(0)
  let issue = $state<string>()
  let drag: { id: number; from: Point; pan: Point } | undefined
  let drawing = $state.raw<{ id: number; points: Point[]; overlay: Overlay; map: string }>()
  const cache = new Cache(api, () => revision++)
  onDestroy(() => cache.close())
  const size = $derived(sheet?.size ?? fallbackSize)
  const fit = $derived(Math.max(0.005, Math.min(width / size, height / size)))
  const scale = $derived(zoom || initialZoom(size))
  const x0 = $derived(zoom ? clampPan(pan[0], width, size * scale) : (width - size * scale) / 2)
  const y0 = $derived(zoom ? clampPan(pan[1], height, size * scale) : (height - size * scale) / 2)
  const mouse = $derived<Point | undefined>(cursor ? [(cursor[0] - x0) / scale, (cursor[1] - y0) / scale] : undefined)
  const over = $derived(mouse ? underCursor(blocks, mouse) : [])
  // New images redraw the canvas. Only a different tile or pixel needs a fresh lookup.
  const tileAtPointer = $derived(hover?.tile)
  const pixelX = $derived(hover?.pixel[0])
  const pixelY = $derived(hover?.pixel[1])
  const spot = resource(async () => {
    const tile = tileAtPointer
    if (!tile || pixelX === undefined || pixelY === undefined) return null
    return api.call('map/world/at', { area: tile.area, x: tile.x * 256 + pixelX, y: -tile.y * 256 + pixelY })
  })
  export function reset() {
    zoom = 0
    pan = [0, 0]
    cursor = undefined
    drag = undefined
    drawing = undefined
  }
  export function focus(r: Rect) {
    const factor = Math.max(fit, (Math.min(width, height) * 0.84) / r.size)
    zoom = factor
    pan = [width / 2 - (r.x + r.size / 2) * factor, height / 2 - (r.y + r.size / 2) * factor]
  }

  function coords(e: MouseEvent): Point {
    const bounds = canvas.getBoundingClientRect()
    return [e.clientX - bounds.left, e.clientY - bounds.top]
  }
  function pixelAt(p: Point) {
    const tile = overlay?.tiles.find((row) => contains(tileRect(row), p))
    if (!overlay || !tile) return
    const pixel = tilePixel(globalPixel(p), tile)
    return { tile, pixel, value: cache.pick(tile, overlay.layer, ...pixel) }
  }

  function down(e: PointerEvent) {
    if (drag || drawing) return
    cursor = coords(e)
    if (!mouse) return
    const panKey = overlay
      ? match(e, 'MapEditor_Map_Information_Pan', 1)
      : match(e, 'MapEditor_World_Map_Drag_Start', 0)
    if (panKey && !locked) {
      e.preventDefault()
      drag = { id: e.pointerId, from: cursor, pan: [x0, y0] }
      canvas.setPointerCapture(e.pointerId)
    } else if (!overlay && over.length && match(e, 'MapEditor_Select_Map_In_World_Map', 2))
      select(over.map((b) => b.name))
    else if (overlay && !busy) {
      const hit = pixelAt(mouse)
      const sample = match(e, 'MapEditor_Map_Information_Pick', 2)
      if (!sample && !match(e, 'MapEditor_Map_Information_Paint', 0)) return
      if (sample || overlay.tool === 'Pick') {
        if (hit?.value !== undefined) pick(hit.value)
        return
      }
      const [x, y] = globalPixel(mouse)
      if (!hit || hit.tile.errors[slot(overlay.layer)]) return
      if (overlay.tool === 'Fill') paint({ Fill: { x: Math.floor(x), y: Math.floor(y) } })
      else {
        canvas.setPointerCapture(e.pointerId)
        drawing = { id: e.pointerId, points: [[x, y]], overlay, map }
      }
    }
  }

  function move(e: PointerEvent) {
    cursor = coords(e)
    if (drag?.id === e.pointerId) {
      pan = [drag.pan[0] + cursor[0] - drag.from[0], drag.pan[1] + cursor[1] - drag.from[1]]
      zoom = scale
    } else if (drawing?.id === e.pointerId && mouse) {
      const next = globalPixel(mouse)
      const prev = drawing.points.at(-1)!
      if (next[0] !== prev[0] || next[1] !== prev[1]) drawing.points.push(next)
    }
  }
  function stop(e: PointerEvent, apply = true) {
    if (drag?.id === e.pointerId) drag = undefined
    if (drawing?.id === e.pointerId) {
      const stroke = drawing
      drawing = undefined
      if (apply && overlay && overlay === stroke.overlay && map === stroke.map) {
        paint({ Brush: { size: overlay.size, points: stroke.points } })
      }
    }
    if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId)
  }
  function wheel(e: WheelEvent) {
    e.preventDefault()
    if (drag || drawing || locked || !e.deltaY) return
    cursor = coords(e)
    const next = zoomAt(scale, [x0, y0], cursor, -Math.sign(e.deltaY))
    if (next.zoom === scale) return
    pan = next.pan
    zoom = next.zoom
  }
  $effect(() => {
    const element = canvas
    element.addEventListener('wheel', wheel, { passive: false })
    return () => element.removeEventListener('wheel', wheel)
  })

  $effect(() => {
    void revision
    const current = mouse ? pixelAt(mouse) : undefined
    hover = current
  })

  $effect(() => {
    void revision
    if (!width || !height) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const density = window.devicePixelRatio || 1
    const w = Math.round(width * density),
      h = Math.round(height * density)
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    ctx.setTransform(density, 0, 0, density, 0, 0)
    ctx.clearRect(0, 0, width, height)
    const bounds = { x: -x0 / scale, y: -y0 / scale, right: (width - x0) / scale, bottom: (height - y0) / scale }
    const pos = ({ x, y, size }: Rect): [number, number, number, number] => [
      x0 + x * scale,
      y0 + y * scale,
      size * scale,
      size * scale,
    ]
    cache.begin()
    ctx.imageSmoothingEnabled = true
    if (sheet) {
      const detail = levelFor(sheet, scale)
      const lowest = sheet.scales.length - 1
      const levels = Array.from({ length: lowest - detail }, (_, i) => lowest - i)
      if (detail > 0) levels.push(detail - 1)
      levels.push(detail)
      for (const level of levels) {
        for (const cell of sheet.cells) {
          if (cell.level !== level || cell.map !== map) continue
          const area = rect(sheet, cell)
          if (!inBounds(area, bounds)) continue
          const image = cache.image(cell, level === lowest || level === detail)
          if (!image) continue
          const [x, y, w, h] = pos(area)
          ctx.drawImage(
            image,
            Math.floor(x),
            Math.floor(y),
            Math.ceil(x + w) - Math.floor(x),
            Math.ceil(y + h) - Math.floor(y),
          )
        }
      }
    }
    ctx.lineWidth = 1
    ctx.font = '12px system-ui'
    ctx.textBaseline = 'top'
    if (overlay) {
      ctx.imageSmoothingEnabled = false
      for (const tile of overlay.tiles) {
        const r = tileRect(tile)
        if (!inBounds(r, bounds)) continue
        const invalid = tile.errors[slot(overlay.layer)]
        const pic = invalid ? undefined : cache.plane(tile, overlay.layer, overlay.colors)
        const box = pos(r)
        if (pic) ctx.drawImage(pic, ...box)
        if (overlay.outlines) {
          ctx.strokeStyle = invalid ? '#ff756a' : tile.dirty ? '#ffd267' : '#ffffff87'
          ctx.strokeRect(...box)
          if (box[2] > 118) {
            ctx.fillStyle = '#10161ab0'
            ctx.fillRect(box[0], box[1], 110, 19)
            ctx.fillStyle = tile.dirty ? '#ffd267' : '#fff'
            ctx.fillText(tile.name, box[0] + 3, box[1] + 2)
          }
        }
      }
      if (cursor && overlay.tool === 'Brush') {
        const radius = overlay.size * scale * 2
        if (drawing) {
          ctx.beginPath()
          for (const [i, pixel] of drawing.points.entries()) {
            const [a, b] = imagePoint(pixel)
            const x = x0 + a * scale,
              y = y0 + b * scale
            if (!i) ctx.moveTo(x, y)
            ctx.lineTo(x, y)
          }
          ctx.lineCap = 'round'
          ctx.lineJoin = 'round'
          ctx.lineWidth = 2 * radius
          const c = overlay.colors.slice(4 * overlay.value, 4 * overlay.value + 3)
          ctx.strokeStyle = overlay.value === 255 ? '#ffffff7f' : 'rgba(' + c.join(',') + ',0.6)'
          ctx.stroke()
        }
        ctx.beginPath()
        ctx.arc(...cursor, Math.max(radius, 1), 0, 2 * Math.PI)
        ctx.strokeStyle = '#000b'
        ctx.lineWidth = 3
        ctx.stroke()
        ctx.strokeStyle = '#fff'
        ctx.lineWidth = 1
        ctx.stroke()
      }
    } else {
      for (const block of blocks) {
        if (!inBounds(block, bounds)) continue
        const picked = selected.includes(block.name)
        const near = over.includes(block)
        if (!shown[block.level] && !picked && !near) continue
        const r = pos(block)
        if (near || picked) {
          ctx.fillStyle = near ? '#f9cf7018' : '#77eace24'
          ctx.fillRect(...r)
        }
        ctx.strokeStyle = near
          ? '#ffe093'
          : picked
            ? '#74ebc7'
            : loaded.has(block.name)
              ? '#83e196'
              : ['#fff9', '#ecc77fb8', '#8bdafbcb'][block.level]!
        ctx.lineWidth = near || picked ? 2 : 1
        ctx.strokeRect(...r)
        if (r[2] > 120) {
          ctx.fillStyle = '#111a'
          ctx.fillRect(r[0], r[1], 104, 18)
          ctx.fillStyle = '#fff'
          ctx.fillText(block.name, r[0] + 4, r[1] + 2)
        }
      }
    }
    const result = cache.end()
    pending = result.pending
    issue = result.error
  })
</script>

<div class="canvas" bind:clientWidth={width} bind:clientHeight={height}>
  <canvas
    bind:this={canvas}
    aria-label={t('MAP_MapInfo_Window_Title')}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={stop}
    onlostpointercapture={(e) => stop(e, false)}
    onpointercancel={(e) => stop(e, false)}
    onpointerleave={() => {
      if (!drag && !drawing) cursor = undefined
    }}
    oncontextmenu={(e) => e.preventDefault()}
  >
  </canvas>
  <div class="readout" role="tooltip">
    {#if pending}<span>{t('MAP_World_Streaming', pending)}</span>{/if}
    {#if hover}
      <span>{t('MAP_MapInfo_Tooltip_Tile', hover.tile.name, ...hover.pixel)} · {hover.value ?? '—'}</span>
      {#if !spot.loading}
        {#each spot.value ?? [] as row (row.layer)}
          <span>
            {t('MAP_MapInfo_Layer_' + row.layer)}
            {row.value}
            {row.value === 255 ? t('MAP_MapInfo_Value_None_Name') : (row.name ?? '')}
          </span>
        {/each}
      {/if}
    {:else if !overlay && over.length}
      <span>{over.map((b) => [b.name, b.alias].filter(Boolean).join(' ')).join(' · ')}</span>
    {/if}
    <span>{(scale * 100).toFixed(1)}%</span>
  </div>
  {#if issue}<div class="warning">
      {issue}<Button onclick={() => cache.retry()}>{t('MAP_World_Retry')}</Button>
    </div>{/if}
</div>

<style>
  .canvas {
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: #15181c;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    touch-action: none;
    cursor: crosshair;
    outline-offset: -2px;
  }
  .readout {
    position: absolute;
    bottom: 6px;
    left: 6px;
    right: 6px;
    display: flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
    pointer-events: none;
  }
  span,
  .warning {
    background: #16181bd9;
    color: #eee;
    padding: 4px 8px;
    border-radius: 3px;
    font-variant-numeric: tabular-nums;
  }
  span:last-child {
    margin-left: auto;
  }
  .warning {
    position: absolute;
    top: 6px;
    left: 6px;
    color: #ffb186;
    max-width: 90%;
    overflow-wrap: anywhere;
  }
</style>
