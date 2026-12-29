import { describe, expect, it } from 'vitest'
import { affected, interrupts, shortFunction } from './options'

describe('battle controls', () => {
  it('uses the final goal or global action component and preserves edge delimiters', () => {
    expect(shortFunction(null)).toBe('?')
    expect(shortFunction('Wolf_Act01')).toBe('Act01')
    expect(shortFunction('Goal.Act01')).toBe('Act01')
    expect(shortFunction('Goal.ActAfter_AdjustSpace')).toBe('AdjustSpace')
    for (const name of ['Act01', '_Unknown', 'Tail.', '']) expect(shortFunction(name)).toBe(name)
  })
  it('offers script-specific interrupts once and keeps a custom binding from the previous goal', () => {
    const choices = interrupts(['Damaged', 'AnyHit', 'AnyHit'], 'UsedAbility')
    expect(choices[0]).toBe('')
    expect(choices.slice(-2)).toEqual(['AnyHit', 'UsedAbility'])
    expect(choices.filter((v) => v === 'Damaged')).toHaveLength(1)
    expect(interrupts([], '').filter((v) => v === '')).toHaveLength(1)
  })
})

describe('battle scene invalidation', () => {
  it('only follows Lua selection and changes in the owning project', () => {
    const change = { kind: 'view-changed', project: 1, editor: 'lua', view: 0, change: 'Selection' } as const
    expect(affected(1, change)).toBe(true)
    expect(affected(2, change)).toBe(false)
    expect(affected(1, { ...change, editor: 'map' })).toBe(false)
    expect(affected(1, { kind: 'files-changed', project: 1, unsaved: [] })).toBe(true)
    expect(affected(1, { kind: 'files-changed', project: 2, unsaved: [] })).toBe(false)
  })
  it('includes floor, environment, simulation, locale and global resets', () => {
    const changed = (...keys: string[]) => affected(5, { kind: 'settings-changed', keys })
    expect(changed('TimeActEditor_Floor_Material')).toBe(true)
    expect(changed('Viewport_Environment_Map')).toBe(true)
    expect(changed('MapEditor_FirstPerson_Height', 'LuaEditor_TimeAct_Bullets')).toBe(true)
    expect(changed('MapEditor_FirstPerson_Height')).toBe(false)
    expect(changed()).toBe(true)
    expect(affected(5, { kind: 'locale-changed' })).toBe(true)
  })
})
