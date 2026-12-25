import type { GraphNode } from './types'

export interface Point {
  x: number
  y: number
}
export interface Box extends Point {
  width: number
  height: number
}

/** What is shown of the plane: a point of it, in rem, is at `x + point * scale` pixels. */
export interface Shown extends Point {
  zoom: number
}

export const LEAST = 0.1
export const MOST = 2

export function boundsOf(nodes: readonly Box[]): Box {
  if (!nodes.length) return { x: 0, y: 0, width: 0, height: 0 }
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { x, y, width, height } of nodes) {
    left = Math.min(left, x)
    top = Math.min(top, y)
    right = Math.max(right, x + width)
    bottom = Math.max(bottom, y + height)
  }
  return { x: left, y: top, width: right - left, height: bottom - top }
}

export const isIn = (a: Box, b: Box) =>
  a.x <= b.x + b.width && b.x <= a.x + a.width && a.y <= b.y + b.height && b.y <= a.y + a.height

/** From the right side of a node to the left side of another one. A link to the same node goes around above it. */
export function curve(from: Point, to: Point, around?: Box): string {
  if (around) {
    const top = around.y - 1.2
    const [right, left] = [from.x + 1.5, to.x - 1.5]
    return `M${from.x} ${from.y}C${right} ${from.y} ${right} ${top} ${around.x + around.width / 2} ${top}S${left} ${to.y} ${to.x} ${to.y}`
  }
  const bend = Math.max(Math.abs(to.x - from.x) / 2, 2.5)
  return `M${from.x} ${from.y}C${from.x + bend} ${from.y} ${to.x - bend} ${to.y} ${to.x} ${to.y}`
}

const middle = ({ x, y, width, height }: Box): Point => ({ x: x + width / 2, y: y + height / 2 })

/** The nearest node in a direction, for the arrow keys. */
export function neighbour(nodes: readonly GraphNode[], from: GraphNode, dx: number, dy: number): GraphNode | undefined {
  const start = middle(from)
  let best: { node: GraphNode; distance: number } | undefined
  for (const node of nodes) {
    const { x, y } = middle(node)
    const ahead = (x - start.x) * dx + (y - start.y) * dy
    const aside = Math.abs((x - start.x) * dy) + Math.abs((y - start.y) * dx)
    // What is more beside it than ahead is in another direction
    if (ahead <= 0.1 || aside > ahead * 2) continue
    const distance = ahead + aside * 2
    if (!best || distance < best.distance) best = { node, distance }
  }
  return best?.node
}
