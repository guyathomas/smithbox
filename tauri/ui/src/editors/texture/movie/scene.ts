/** The instances of a movie at a frame (`MovieScene.cs`), and what the page works out of them. */
import type { MovieLabel, MovieNode, MovieScene } from '../../../bindings/ed-texture/movies'

type Matrix = MovieNode['world']
type Box = NonNullable<MovieNode['bounds']>
export interface Point {
  x: number
  y: number
}

export interface SceneNode extends Omit<MovieNode, 'parent'> {
  index: number
  parent: SceneNode | undefined
  children: SceneNode[]
  /** The placements from the outermost instance to this one, which say at other frames too which one it is. */
  path: number[]
  key: string
  label: string
}
export interface Scene extends Omit<MovieScene, 'nodes'> {
  nodes: SceneNode[]
  roots: SceneNode[]
  byKey: Map<string, SceneNode>
}

export function toScene({ nodes: found, ...rest }: MovieScene): Scene {
  const nodes: SceneNode[] = []
  for (const [index, node] of found.entries()) {
    const parent = node.parent === null ? undefined : nodes[node.parent]
    const path = [...(parent?.path ?? []), node.origin]
    const character = rest.characters[node.character]
    const kind = !character ? 'Missing' : character.kind === 'Other' ? character.name : character.kind
    const label = node.name
      ? `[${node.depth}] ${node.name}  (${kind} ${node.character})`
      : `[${node.depth}] ${kind} ${node.character}`
    const made: SceneNode = { ...node, index, parent, children: [], path, key: path.join('/'), label }
    parent?.children.push(made)
    nodes.push(made)
  }
  const byKey = new Map(nodes.map((node) => [node.key, node]))
  return { ...rest, nodes, roots: nodes.filter(({ parent }) => !parent), byKey }
}

/** The names from the outermost instance, as the game finds one. */
export function namePath(node: SceneNode): string {
  const own = node.name || `[${node.depth}]`
  return node.parent ? `${namePath(node.parent)}/${own}` : own
}

/** The nearest instance that has a name, which is what the game can find, or else the instance itself. */
export function namedOrSelf(node: SceneNode): SceneNode {
  for (let at: SceneNode | undefined = node; at; at = at.parent) if (at.name) return at
  return node
}

export function isIn(node: SceneNode, outer: SceneNode): boolean {
  for (let at: SceneNode | undefined = node; at; at = at.parent) if (at === outer) return true
  return false
}

/** Those that are hidden in the preview, by themselves or by what they are in. */
export function hiddenOf(scene: Scene, hidden: ReadonlySet<string>): Set<SceneNode> {
  const found = new Set<SceneNode>()
  if (hidden.size === 0) return found
  for (const node of scene.nodes) {
    if (hidden.has(node.key) || (node.parent && found.has(node.parent))) found.add(node)
  }
  return found
}

/** What is drawn, back to front. */
export const drawOrder = ({ nodes, characters }: Scene, hidden: ReadonlySet<SceneNode>) =>
  nodes.filter((node) => {
    const isLeaf = characters[node.character] && characters[node.character]!.kind !== 'Sprite'
    return isLeaf && node.drawn && node.bounds && !hidden.has(node)
  })

export const apply = ([a, b, c, d, e, f]: Matrix, { x, y }: Point): Point => ({
  x: x * a + y * c + e,
  y: x * b + y * d + f,
})

/** `a`, then `b`. */
export const multiply = (a: Matrix, b: Matrix): Matrix => [
  a[0] * b[0] + a[1] * b[2],
  a[0] * b[1] + a[1] * b[3],
  a[2] * b[0] + a[3] * b[2],
  a[2] * b[1] + a[3] * b[3],
  a[4] * b[0] + a[5] * b[2] + b[4],
  a[4] * b[1] + a[5] * b[3] + b[5],
]

/** Undefined for one that makes everything flat. */
function inverse([a, b, c, d, e, f]: Matrix): Matrix | undefined {
  const determinant = a * d - b * c
  // As small as what C# can't invert
  if (!(Math.abs(determinant) >= 1.4e-45)) return undefined
  const by = 1 / determinant
  return [d * by, -b * by, -c * by, a * by, (c * f - d * e) * by, (b * e - a * f) * by]
}

/** Top left, top right, bottom right, bottom left. */
export const corners = ([left, top, right, bottom]: Box, matrix: Matrix) =>
  [
    { x: left, y: top },
    { x: right, y: top },
    { x: right, y: bottom },
    { x: left, y: bottom },
  ].map((at) => apply(matrix, at))

/** The frontmost of what is drawn at a place of the stage. */
export function pick(order: readonly SceneNode[], at: Point): SceneNode | undefined {
  for (let index = order.length - 1; index >= 0; index--) {
    const node = order[index]!
    const matrix = inverse(node.world)
    if (!matrix || !node.bounds) continue
    const { x, y } = apply(matrix, at)
    const [left, top, right, bottom] = node.bounds
    const isIn = (value: number, a: number, b: number) => value >= Math.min(a, b) && value <= Math.max(a, b)
    if (isIn(x, left, right) && isIn(y, top, bottom)) return node
  }
  return undefined
}

/**
 * How far each instance moves on the stage when one is moved by a way there. Each use of a sprite moves what was moved in it, so
 * this isn't only the instance itself.
 */
export function shifts(scene: Scene, moved: SceneNode, by: Point): Map<SceneNode, Point> {
  const direction = ([a, b, c, d]: Matrix, at: Point) => apply([a, b, c, d, 0, 0], at)
  const back = moved.parent && inverse(moved.parent.world)
  // Whole twentieths of a pixel, as the file has them
  const inParent = back ? direction(back, by) : by
  const local = { x: Math.round(inParent.x * 20) / 20, y: Math.round(inParent.y * 20) / 20 }
  const found = new Map<SceneNode, Point>()
  for (const node of scene.nodes) {
    const outer = node.parent && found.get(node.parent)
    const own = node.origin === moved.origin ? (node.parent ? direction(node.parent.world, local) : local) : undefined
    if (outer || own) {
      found.set(node, { x: (outer?.x ?? 0) + (own?.x ?? 0), y: (outer?.y ?? 0) + (own?.y ?? 0) })
    }
  }
  return found
}

/** The text of a field without its tags. */
export function plainText(text: string, html: boolean): string {
  let plain = text
  if (html) {
    const field = document.createElement('textarea')
    // Only entities are left. A line break at the start of a textarea would get lost
    field.innerHTML = `.${text.replace(/<br\s*\/?>|<\/p>/gi, '\n').replace(/<[^>]*>/g, '')}`
    plain = field.value.slice(1)
  }
  return plain.replace(/\r\n?/g, '\n').replace(/\n+$/, '')
}

const SMALLEST = 0.05
const LARGEST = 16
/** Where the stage is: its origin in pixels of the screen, and how large it is. */
export interface Camera extends Point {
  zoom: number
}

/** Larger or smaller, with the place at `at` of the screen where it is. */
export function zoomAt({ x, y, zoom }: Camera, at: Point, to: number): Camera {
  const next = Math.min(LARGEST, Math.max(SMALLEST, to))
  return { x: at.x - ((at.x - x) / zoom) * next, y: at.y - ((at.y - y) / zoom) * next, zoom: next }
}

export function fit([left, top, right, bottom]: Box, width: number, height: number): Camera {
  const [across, down] = [right - left, bottom - top]
  if (across <= 0 || down <= 0) return { x: 0, y: 0, zoom: 0.5 }
  const zoom = Math.min(LARGEST, Math.max(SMALLEST, Math.min(width / across, height / down) * 0.95))
  return { x: (width - across * zoom) / 2 - left * zoom, y: (height - down * zoom) / 2 - top * zoom, zoom }
}

/** What a color is after the changes of an instance and of those that it is in. */
export const tint = (color: readonly number[], { mult, add }: Pick<MovieNode, 'mult' | 'add'>) =>
  color.map((value, index) => Math.min(1, Math.max(0, value * mult[index]! + add[index]!)))

export const labelOptions = (labels: readonly MovieLabel[]) =>
  labels.map(({ name, frame, tag }) => ({ value: `${tag}`, label: `${name}  (${frame})` }))
