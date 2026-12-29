import { describe, it, expect } from 'vitest'
import { compassRotation } from './heading'
import { measure, metres } from './distance'
import { groupSites } from '../visibility/attach'

it('measures the signed height separately and rounds only the displayed values', () => {
  expect(measure([0, 0, 0], null)).toBeUndefined()
  expect(measure([-1, 13, 17], [2, 1, 21])).toEqual({
    distance: '13',
    horizontal: '5',
    vertical: '-12',
    delta: ['3', '-12', '4'],
  })
  expect(metres(0.001, 2)).toBe('0')
  expect(metres(10.1189, 2)).toBe('10.12')
})

describe('rotation about the vertical axis', () => {
  it('tracks the view right vector, even when looking straight down', () => {
    const view = new Float32Array(16)
    view[0] = 1
    expect(compassRotation(view, 90)).toBeCloseTo(Math.PI / 2)
    view[0] = 0
    view[8] = -1
    expect(compassRotation(view, 90)).toBeCloseTo(0)
    view[8] = 1
    expect(compassRotation(view, 0)).toBeCloseTo(Math.PI / 2)
  })
})
describe('Nightreign attach-point choices', () => {
  it('counts distinct patterns and keeps variations separate at one attach point', () => {
    const site = { row: 1, variation: 7, attachRow: 9, region: 0, pattern: 22, base: null, baseName: '' }
    const matches = groupSites([
      site,
      { ...site, variation: 8 },
      { ...site, row: 2 },
      { ...site, pattern: 26, variation: 8 },
    ])
    expect(matches.map((m) => [m.id, [...m.patterns]])).toEqual([
      ['9/8', [22, 26]],
      ['9/7', [22]],
    ])
  })
})
