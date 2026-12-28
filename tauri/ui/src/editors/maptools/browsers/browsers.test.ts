import { expect, it, vi } from 'vitest'
import { clipboard, gate, heading, identifiers } from './shared'
import type { Group, Link } from '../../../bindings/ed-maptools/browsers'

vi.mock('$lib/kit', () => ({ t: (key: string, ...args: unknown[]) => [key, ...args].join('|') }))
vi.mock('$lib/shell', () => ({ openPanel: vi.fn() }))
vi.mock('../../map/ui/shared.svelte', () => ({}))

const assigned = { identifier: 9002, name: 'Gate', object: 102, alias: 'Bridge' }
const ids = { map: 'm10_00_00_00', count: 11, base: 9000, assigned: [assigned] }

it('filters sparse IDs without removing free slots from an exact search', () => {
  expect(identifiers(ids, '', false, true)).toEqual([{ id: 9002, entry: assigned }])
  expect(identifiers(ids, '9001', true, false)).toEqual([{ id: 9001, entry: undefined }])
  expect(identifiers(ids, '900', false, false)).toHaveLength(10)
  expect(identifiers(ids, '9001', true, true)).toEqual([])
  expect(identifiers(null, '', false, false)).toEqual([])
})

it('uses the original name and semicolon separator for copying an assigned slot', () => {
  expect(clipboard(9002, assigned).map((item) => item.value)).toEqual(['9002', 'Gate', '9002;Gate'])
  expect(clipboard(9000, undefined)).toEqual([{ action: 'CopyId', value: '9000' }])
})

const link: Link = { object: null, name: 'bridge', collision: 'ground', state: 30, inverted: true }
const group: Group = { map: 'm60_44_50_00', alias: '', view: null, back: null, links: [link] }
it('keeps an unscanned return path distinct from a one-way link', () => {
  expect(heading(group, false)).toContain('Back_Unknown')
  expect(heading({ ...group, back: 0 }, false)).toContain('Back_None')
  expect(heading({ ...group, back: 0 }, true)).toContain('Incoming_One_Way')
  expect(heading({ ...group, back: 2, alias: 'Field' }, false)).toContain('Back_Count|2')
})

it('shows the gate condition and avoids inventing a gate for an unhandled state', () => {
  expect(gate(link)).toBe('MAP_Connections_Gate_Off|330')
  expect(gate({ ...link, state: 0, inverted: false })).toBe('MAP_Connections_Gate_On|300')
  expect(gate({ ...link, state: 12, inverted: false })).toBe('MAP_Connections_Gate_Never')
  expect(gate({ ...link, state: 11 })).toBe('')
  expect(gate({ ...link, state: 99 })).toBe('')
})
