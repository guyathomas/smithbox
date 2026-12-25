/** Draws the stage (`MovieView.Canvas.cs`). */
import type { MovieImages } from './pictures.svelte'
import { corners, multiply, plainText, tint, type Camera, type Point, type Scene, type SceneNode } from './scene'

const WHITE = [1, 1, 1, 1]
/** Of an image that wasn't found, of a shape and of a text. */
const OUTLINES = { image: 'rgb(255 77 204 / 50%)', shape: 'rgb(102 204 255 / 40%)', text: 'rgb(255 217 77 / 35%)' }

export interface Drawing {
  scene: Scene
  /** Back to front. */
  order: SceneNode[]
  /** How far instances are from their places while one is dragged. */
  moved: Map<SceneNode, Point> | undefined
  camera: Camera
  width: number
  height: number
  bounds: boolean
  text: boolean
  font: string
  image: (name: string, color: readonly number[]) => ReturnType<MovieImages['get']>
  outlines: { node: SceneNode; color: string; width: number; origin?: boolean }[]
}

const css = ([r, g, b, a]: readonly number[]) => `rgb(${r! * 255} ${g! * 255} ${b! * 255} / ${a})`

export function draw(context: CanvasRenderingContext2D, drawing: Drawing, dpr: number) {
  const { scene, order, moved, camera, width, height } = drawing
  const base: SceneNode['world'] = [camera.zoom, 0, 0, camera.zoom, camera.x, camera.y]
  /** From an instance to the screen. */
  const matrixOf = (node: SceneNode, before?: SceneNode['world']) => {
    const [a, b, c, d, e, f] = node.world
    const by = moved?.get(node)
    const world: SceneNode['world'] = by ? [a, b, c, d, e + by.x, f + by.y] : node.world
    return multiply(before ? multiply(before, world) : world, base)
  }
  const reset = () => context.setTransform(dpr, 0, 0, dpr, 0, 0)
  const path = (points: Point[]) => {
    context.beginPath()
    points.forEach(({ x, y }, index) => (index ? context.lineTo(x, y) : context.moveTo(x, y)))
    context.closePath()
  }
  const outline = (points: Point[], color: string, line = 1) => {
    context.strokeStyle = color
    context.lineWidth = line
    path(points)
    context.stroke()
  }
  /** False when there is no image to draw. */
  const image = (
    node: SceneNode,
    name: string,
    size: { width: number; height: number },
    matrix: SceneNode['world'],
  ) => {
    const [r, g, b, a] = tint(WHITE, node) as [number, number, number, number]
    const found = drawing.image(name, [r, g, b])
    if (!found) return false
    const [m11, m12, m21, m22, x, y] = matrix
    context.setTransform(m11 * dpr, m12 * dpr, m21 * dpr, m22 * dpr, x * dpr, y * dpr)
    context.globalAlpha = a
    context.drawImage(found, 0, 0, size.width, size.height)
    context.globalAlpha = 1
    reset()
    return true
  }

  reset()
  context.fillStyle = '#141417'
  context.fillRect(0, 0, width, height)
  const stage = corners(scene.stage, base)
  path(stage)
  context.fillStyle = '#29292e'
  context.fill()

  for (const node of order) {
    const character = scene.characters[node.character]
    if (!character || !node.bounds) continue
    const matrix = matrixOf(node)
    const box = corners(node.bounds, matrix)
    if (character.kind === 'Image') {
      if (!image(node, character.file, character, matrix) && drawing.bounds) outline(box, OUTLINES.image)
    } else if (character.kind === 'Shape') {
      const { fill } = character
      if (fill?.kind === 'Solid' || fill?.kind === 'Gradient') {
        const [r, g, b, a] = fill.color
        path(box)
        context.fillStyle = css(tint([r, g, b, fill.kind === 'Gradient' ? a * 0.6 : a], node))
        context.fill()
        continue
      }
      if (fill?.kind === 'Bitmap') {
        context.save()
        path(box)
        context.clip()
        const isDrawn = image(node, fill.file, fill, matrixOf(node, fill.matrix))
        context.restore()
        if (isDrawn) continue
      }
      if (drawing.bounds) outline(box, OUTLINES.shape)
    } else if (character.kind === 'Text') {
      if (drawing.bounds) outline(box, OUTLINES.text)
      if (!drawing.text) continue
      const text = plainText(character.text, character.html)
      // Not turned, and as large as the instance
      const scale = Math.hypot(node.world[2], node.world[3]) * camera.zoom
      const size = (character.fontHeight || 20) * scale
      if (!text || size < 3) continue
      const [xs, ys] = [box.map(({ x }) => x), box.map(({ y }) => y)]
      const [left, right] = [Math.min(...xs), Math.max(...xs)]
      const [top, bottom] = [Math.min(...ys), Math.max(...ys)]
      context.save()
      context.beginPath()
      context.rect(left - 1, top - 1, right - left + 2, bottom - top + 1 + size * 0.3)
      context.clip()
      context.font = `${size}px ${drawing.font}`
      context.textBaseline = 'top'
      context.fillStyle = css(tint(character.color, node))
      const margin = character.margin * scale
      const isCenter = character.align === 2
      const isRight = character.align === 1
      context.textAlign = isCenter ? 'center' : isRight ? 'right' : 'left'
      const x = isCenter ? (left + right) / 2 : isRight ? right - margin : left + margin
      text.split('\n').forEach((line, index) => context.fillText(line, x, top + 2 * scale + index * size * 1.15))
      context.restore()
      reset()
    }
  }

  outline(stage, '#8c8c99')
  for (const { node, color, width, origin } of drawing.outlines) {
    const by = moved?.get(node) ?? { x: 0, y: 0 }
    if (node.bounds && !node.children.length) outline(corners(node.bounds, matrixOf(node)), color, width)
    else if (node.worldBounds) {
      const [left, top, right, bottom] = node.worldBounds
      outline(corners([left + by.x, top + by.y, right + by.x, bottom + by.y], base), color, width)
    }
    if (!origin) continue
    const [, , , , x, y] = matrixOf(node)
    context.beginPath()
    context.arc(x, y, 3.5, 0, Math.PI * 2)
    context.fillStyle = color
    context.fill()
  }
}
