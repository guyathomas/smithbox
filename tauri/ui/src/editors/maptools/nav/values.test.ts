import { describe, it, expect } from 'vitest'
import { parseCost, changeShape } from './values'

describe('gate costs in metres', () => {
  it('distinguishes unreachable and free edges', () => {
    for (const text of ['', ' - ', '  ']) expect(parseCost(text)).toBeNull()
    expect(parseCost('0')).toBe(0)
  })
  it('accepts finite single precision decimals and rejects partial input', () => {
    for (const text of ['+1.25', '10', '4e-2', '.5', ' 6. ']) expect(parseCost(text)).toBe(Math.fround(Number(text)))
    for (const text of ['-1', '0x100', 'Infinity', 'NaN', '1e55', '1.25m', '5,1'])
      expect(parseCost(text)).toBeUndefined()
  })
})

describe('generation settings', () => {
  it('moves the default tolerance with the face shape', () => {
    expect(changeShape({ triangular: false, contourError: 0.15 }, true)).toEqual({
      triangular: true,
      contourError: 0.4,
    })
    expect(changeShape({ triangular: true, contourError: Math.fround(0.4) }, false).contourError).toBe(0.15)
  })
  it('preserves a custom tolerance', () => {
    expect(changeShape({ triangular: true, contourError: 0.28 }, false).contourError).toBe(0.28)
  })
})
