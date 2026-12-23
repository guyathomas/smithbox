/** Draws the ruler and the rows. Everything is where `hit.ts` finds it. */
import { ticks, type Axis, type Span } from './axis'
import { edgesOf } from './hit'
import type { Look } from './look.svelte'
import { LEAST_BAR, MARK } from './sizes'
import type { Size } from './Surface.svelte'
import type { Band, Bar, Mark, Row } from './types'

export interface RulerScene {
  look: Look
  axis: Axis
  extent: Span
  /** Pixels on the left of the track, which marks at its start reach into. */
  margin: number
  bands: readonly Band[]
  /** Frames between the labels, and between the lines. */
  labels: number
  lines: number
  tickLabel: (at: number) => string
}

export interface RowsScene extends Omit<RulerScene, 'tickLabel'> {
  rows: readonly Row[]
  bars: readonly Bar[]
  marks: readonly Mark[]
  /** The height of a row. */
  line: number
  top: number
}

type Context = CanvasRenderingContext2D

/** Sizes in pixels of the C# program at UI scale 1, and places on whole pixels of the screen. */
function rulesOf({ rem }: Look, { ratio }: Size) {
  const snap = (value: number) => Math.round(value * ratio) / ratio
  const px = (pixels: number) => Math.max(Math.round((pixels * rem * ratio) / 14), 1) / ratio
  return { snap, px }
}

export function paintRuler(context: Context, scene: RulerScene, size: Size) {
  const { look, axis, extent, margin, labels, lines, tickLabel } = scene
  const { snap, px } = rulesOf(look, size)
  const { width, height } = size
  context.fillStyle = look.color('var(--ImGui_TitleBarBg)')
  context.fillRect(0, 0, width, height)
  context.fillStyle = look.color('var(--kit-line)')
  context.fillRect(0, height - px(1), width, px(1))
  for (const at of ticks(axis, lines, extent)) {
    context.fillRect(snap(margin + axis.toX(at)), height - px(4), px(1), px(4))
  }
  context.font = look.small
  context.textBaseline = 'middle'
  context.fillStyle = look.color('var(--kit-muted)')
  for (const at of ticks(axis, labels, extent)) {
    const x = snap(margin + axis.toX(at))
    context.fillRect(x, height - px(8), px(1), px(8))
    const label = tickLabel(at)
    // Half a number would be another number
    if (x + px(3) + widthOf(context, label) <= width) context.fillText(label, x + px(3), snap(height * 0.42))
  }
  for (const band of scene.bands) if (band.ruler !== false) paintBand(context, band, scene, size)
}

export function paintRows(context: Context, scene: RowsScene, size: Size) {
  const { look, axis, extent, margin, rows, line, top, lines, labels } = scene
  const { snap, px } = rulesOf(look, size)
  const { width, height } = size
  context.fillStyle = look.color('var(--ImGui_ChildBg)')
  context.fillRect(0, 0, width, height)
  const last = Math.min(Math.ceil((top + height) / line), rows.length)
  for (let row = Math.floor(top / line); row < last; row++) {
    const active = rows[row]!.tone === 'active'
    if (row % 2 && !active) continue
    context.fillStyle = look.color(active ? 'var(--ImGui_Input_Background_Hover)' : 'var(--ImGui_Input_Background)')
    const y = snap(row * line - top)
    context.fillRect(0, y, width, snap((row + 1) * line - top) - y)
  }
  for (const [step, color] of [
    [lines, 'color-mix(in srgb, var(--ImGui_Border) 50%, transparent)'],
    [labels, 'var(--ImGui_Border)'],
  ] as const) {
    context.fillStyle = look.color(color)
    for (const at of ticks(axis, step, extent)) context.fillRect(snap(margin + axis.toX(at)), 0, px(1), height)
  }
  for (const band of scene.bands) if (!band.over) paintBand(context, band, scene, size)
  paintBars(context, scene, size)
  paintMarks(context, scene, size)
  for (const band of scene.bands) if (band.over) paintBand(context, band, scene, size)
}

function paintBand(context: Context, band: Band, { look, axis, margin }: RulerScene | RowsScene, size: Size) {
  const { snap, px } = rulesOf(look, size)
  // Not further than what is seen: the ends may be infinite
  const x = (at: number) => snap(Math.min(Math.max(margin + axis.toX(at), -9), size.width + 9))
  const from = x(band.from)
  if (band.color) {
    context.fillStyle = look.color(band.color)
    context.fillRect(from, 0, x(band.to) - from, size.height)
  }
  if (!band.edge) return
  context.fillStyle = look.color(band.edge)
  context.fillRect(from, 0, px(1), size.height)
  if (band.to !== band.from) context.fillRect(x(band.to), 0, px(1), size.height)
}

function paintBars(context: Context, scene: RowsScene, size: Size) {
  const { look, axis, margin, bars, line, top } = scene
  const { snap, px } = rulesOf(look, size)
  const { width, height } = size
  const places = { axis, extent: scene.extent, rem: look.rem }
  context.font = look.font
  context.textBaseline = 'middle'
  const muted = look.color('var(--kit-muted)')
  const chosen = look.color('var(--ImGui_Input_CheckMark)')
  for (const bar of bars) {
    const above = bar.row * line - top
    if (above >= height || above + line <= 0) continue
    const edges = edgesOf(bar, places)
    if (!edges) continue
    const [from, to] = edges
    if (margin + to < 0 || margin + from > width) continue
    const x = snap(Math.max(margin + from, -9))
    const y = snap(above) + px(1)
    // One pixel is left free, or two bars in a row would look like one
    const wide = Math.max(snap(Math.min(margin + to, width + 9)) - x - px(1), px(LEAST_BAR * 14))
    const high = snap(above + line) - px(1) - y

    context.fillStyle = bar.dull ? look.dull(bar.color) : look.color(bar.color)
    context.fillRect(x, y, wide, high)
    const text = look.textOn(bar.color)
    if (bar.hatched) hatch(context, x, y, wide, high, px(6), px(1), muted)
    if (bar.points) {
      context.fillStyle = text
      const half = Math.max(high / 2 - px(1), 2)
      for (const at of bar.points) diamond(context, margin + axis.toX(at), y + high / 2, half)
    }
    if (bar.corner) {
      const side = Math.min(px(7), wide, high)
      context.fillStyle = look.color(bar.corner)
      context.beginPath()
      context.moveTo(x + wide - side, y)
      context.lineTo(x + wide, y)
      context.lineTo(x + wide, y + side)
      context.fill()
    }
    if (bar.outline) frame(context, x, y, wide, high, px(1), look.color(bar.outline))
    if (bar.selected) {
      frame(context, x, y, wide, high, px(2), chosen)
      if (bar.primary) frame(context, x + px(2), y + px(2), wide - px(4), high - px(4), px(1), text)
    }
    if (bar.label) {
      // The name stays in sight when the bar begins further left
      const begin = Math.max(x, 0) + px(4)
      const label = cut(context, bar.label, Math.min(x + wide, width) - begin - px(3), px(14))
      context.fillStyle = bar.dull ? muted : text
      if (label) context.fillText(label, begin, snap(y + high / 2) + px(1) / 2)
    }
  }
}

function frame(context: Context, x: number, y: number, wide: number, high: number, thick: number, color: string) {
  if (wide <= 0 || high <= 0) return
  const side = Math.min(thick, wide / 2)
  context.fillStyle = color
  context.fillRect(x, y, wide, thick)
  context.fillRect(x, y + high - thick, wide, thick)
  context.fillRect(x, y, side, high)
  context.fillRect(x + wide - side, y, side, high)
}

function hatch(
  context: Context,
  x: number,
  y: number,
  wide: number,
  high: number,
  apart: number,
  thick: number,
  color: string,
) {
  context.save()
  context.beginPath()
  context.rect(x, y, wide, high)
  context.clip()
  context.strokeStyle = color
  context.lineWidth = thick
  context.beginPath()
  for (let at = apart; at < wide + high; at += apart) {
    context.moveTo(x + at, y)
    context.lineTo(x + at - high, y + high)
  }
  context.stroke()
  context.restore()
}

function diamond(context: Context | OffscreenCanvasRenderingContext2D, x: number, y: number, half: number) {
  context.beginPath()
  context.moveTo(x, y - half)
  context.lineTo(x + half, y)
  context.lineTo(x, y + half)
  context.lineTo(x - half, y)
  context.fill()
}

function paintMarks(context: Context, scene: RowsScene, size: Size) {
  const { look, axis, margin, marks, line, top } = scene
  const { ratio } = size
  const first = Math.floor(top / line)
  const count = Math.ceil(size.height / line) + 1
  // A baked clip has a key on every frame: of those that nobody can tell apart, one in each place is enough
  const lastX = new Float64Array(count).fill(-Infinity)
  const lastSprite: (Sprite | undefined)[] = Array.from({ length: count })
  const over: Mark[] = []
  const put = (mark: Mark) => {
    const x = Math.round((margin + axis.toX(mark.at)) * ratio)
    const sprite = spriteOf(look, mark, ratio)
    const row = mark.row - first
    if (lastSprite[row] === sprite && Math.abs(x - lastX[row]!) < sprite.apart) return
    lastX[row] = x
    lastSprite[row] = sprite
    const y = Math.round(((mark.row + 0.5) * line - top) * ratio)
    const { image, half } = sprite
    context.drawImage(image, (x - half) / ratio, (y - half) / ratio, image.width / ratio, image.height / ratio)
  }
  const { view } = axis
  const spare = margin * axis.perPixel
  for (const mark of marks) {
    const row = mark.row - first
    if (row < 0 || row >= count || mark.at < view.start - spare || mark.at > view.start + view.span + spare) continue
    if (mark.selected) over.push(mark)
    else put(mark)
  }
  for (const mark of over) put(mark)
}

interface Sprite {
  image: OffscreenCanvas
  /** From its edge to its middle, in pixels of the screen. */
  half: number
  /** Closer to the last one it isn't drawn. */
  apart: number
}

/** With the look they are for, so a new theme or scale makes them anew. */
const sprites = new WeakMap<Look, Map<string, Sprite>>()

function spriteOf(look: Look, { shape = 'diamond', size = MARK, color, selected }: Mark, ratio: number): Sprite {
  const key = `${shape} ${size} ${selected} ${ratio} ${color}`
  let own = sprites.get(look)
  if (!own) sprites.set(look, (own = new Map()))
  const found = own.get(key)
  if (found) return found
  const radius = size * look.rem * ratio
  const around = selected ? (1.5 / 14) * look.rem * ratio : 0
  const half = Math.ceil(radius + around)
  const image = new OffscreenCanvas(2 * half + 1, 2 * half + 1)
  const context = image.getContext('2d')!
  const middle = half + 0.5
  const draw = (reach: number, fill: string) => {
    context.fillStyle = look.color(fill)
    if (shape === 'diamond') return diamond(context, middle, middle, reach)
    // As large to the eye as a diamond
    const side = Math.round(reach * 0.8)
    context.fillRect(half - side, half - side, 2 * side + 1, 2 * side + 1)
  }
  const chosen = 'var(--ImGui_Input_CheckMark)'
  if (selected) draw(radius + around, chosen)
  // Of several keys only some: the mark stays all in that colour
  draw(radius, selected === 'some' ? chosen : color)
  const sprite = { image, half, apart: Math.max(1, Math.round(radius * 0.75)) }
  own.set(key, sprite)
  return sprite
}

const widths = new Map<string, number>()

function widthOf(context: Context, text: string): number {
  const key = `${context.font} ${text}`
  let width = widths.get(key)
  if (width === undefined) {
    if (widths.size > 20_000) widths.clear()
    width = context.measureText(text).width
    widths.set(key, width)
  }
  return width
}

/** The text, or as much of it as there is room for. Nothing below `least`. */
function cut(context: Context, text: string, room: number, least: number): string {
  if (room < least) return ''
  const width = widthOf(context, text)
  if (width <= room) return text
  // Characters and not what a string counts, or half an emoji could be left
  const characters = [...text]
  let count = Math.floor((characters.length * room) / width)
  const start = () => characters.slice(0, count).join('').trimEnd()
  while (count > 0 && context.measureText(`${start()}…`).width > room) count--
  return count ? `${start()}…` : ''
}
