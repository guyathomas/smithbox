import { expect, test } from 'vitest'
import { has, numbers, painted } from './actions'

test('a stroke spanning words keeps bit 31 unsigned and leaves the displayed snapshot alone', () => {
  const before = [1, 0, 0x80000000]
  const after = painted(before, [31, 32, 63, 65, 65], true)
  expect(after).toEqual([0x80000001, 0x80000001, 0x80000002])
  expect(before).toEqual([1, 0, 0x80000000])
  expect(numbers(after)).toBe('0, 31, 32, 63, 65, 95')
  expect(has(after, 95)).toBe(true)
  expect(painted(after, [31, 32, 63, 65], false)).toEqual(before)
})

test('the summary keeps the first twelve groups in ascending order', () => {
  expect(numbers([0])).toBe('—')
  expect(numbers([0xffffffff])).toBe('0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 …')
})
