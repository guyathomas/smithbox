import { afterEach, expect, it } from 'vitest'
import { setTexts } from '$lib/kit/backend.svelte'
import { describe as material, type Surfaces } from './materials.svelte'

afterEach(() => setTexts({}))

it('describes the current surface and preserves unknown properties even without params', () => {
  setTexts({
    HAVOK_CollisionGen_Material_Description: '{0}: {1}',
    HAVOK_CollisionGen_Material_Description_Property: '{0}: {1}, {2}',
    HAVOK_CollisionGen_Material_Property_Slide1: 'Slide1',
    HAVOK_CollisionGen_Material_Property_Unknown: 'Unknown ({0})',
    HAVOK_CollisionGen_Material_Unnamed: 'Unnamed',
  })
  const rows: Surfaces = [
    [0, null],
    [29, 'Stone'],
  ]
  expect(material(29, rows)).toBe('29: Stone')
  expect(material(429, rows)).toBe('429: Stone, Slide1')
  expect(material(400, rows)).toBe('400: Unnamed, Slide1')
  expect(material(929, rows)).toBe('929: Stone, Unknown (900)')
  expect(material(429, null)).toBe('429: Unnamed, Slide1')
  rows[1]![1] = 'Metal'
  expect(material(429, rows)).toBe('429: Metal, Slide1')
})
