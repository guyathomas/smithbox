import { expect, test } from 'vitest'
import { labelPosition, placeLabels } from '../editor.svelte'

const identity = Float32Array.from({ length: 16 }, (_, i) => Number(i % 5 === 0))
const frame = {
  number: 1,
  input: 0,
  width: 50,
  height: 50,
  isFinal: true,
  drawTime: 0,
  waitTime: 0,
  view: identity,
  projection: identity,
}

test('projects labels through both transforms and clips outside the visible volume', () => {
  const view = identity.slice()
  view[13] = 0.5
  const projection = identity.slice()
  projection[0] = 2
  expect(labelPosition({ ...frame, view, projection }, [-0.25, 0, 1])).toEqual({ x: 25, y: 25 })
  for (const point of [
    [2, 0, 0],
    [0, 2, 0],
    [0, 0, 2],
    [0, 0, -0.1],
  ]) {
    expect(labelPosition(frame, point)).toBeUndefined()
  }
  projection[15] = -1
  expect(labelPosition({ ...frame, projection }, [0, 0, 0])).toBeUndefined()
})

test('prioritises selected markers and stacks coincident bones in available rows', () => {
  const labels = Array.from({ length: 100 }, (_, i) => ({ position: [0, 0, 0], text: String(i), selected: i === 99 }))
  const placed = placeLabels(frame, labels, 200, 100, 20)
  expect(placed).toHaveLength(5)
  expect(placed[0]!.label.text).toBe('99')
  expect(new Set(placed.map(({ y }) => y)).size).toBe(5)
  expect(placed.every(({ x, y }) => x === 100 && y >= 0 && y <= 80)).toBe(true)
})
