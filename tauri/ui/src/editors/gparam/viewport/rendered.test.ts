import { expect, test } from 'vitest'
import { readKeys, partTip } from './rendered'

test('viewport notes follow exact group and field keys even with descriptions hidden', () => {
  const fields: [string, string][] = [
    ['Sun', 'Intensity'],
    ['Sun', 'Direction'],
    ['Moon', 'Intensity'],
  ]
  expect([...readKeys(fields)]).toEqual(['Sun', 'Moon'])
  expect([...readKeys(fields, 'Moon')]).toEqual(['Intensity'])
  expect(readKeys(fields, 'moon').size).toEqual(0)
  expect(partTip('', 'Read in viewport')).toEqual({ text: 'Read in viewport', wide: true })
  expect(partTip('Sky', 'Read in viewport')?.text).toBe('Sky\n\nRead in viewport')
  expect(partTip('', undefined)).toBeUndefined()
})
