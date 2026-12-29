import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import type { Status } from '../../../bindings/ed-maptools/collision-world'
import type { Info } from '../../../bindings/ed-maptools/first-person'
import Panel from '../../map/Panel.test.svelte'
import FirstPerson from './FirstPerson.svelte'

test('Cancel Pick releases the viewport during a rebuild even if collision loading is switched off', async () => {
  setTexts({
    ...texts,
    MAP_FirstPerson_Pick: 'Pick spawn',
    MAP_FirstPerson_Pick_Cancel: 'Cancel pick',
    MAP_FirstPerson_Status_Picking: 'Click to place the spawn',
    MAP_FirstPerson_Status_Picking_Wait: 'Wait for the collision to finish',
    MAP_FirstPerson_Build: 'Build collision',
    MAP_FirstPerson_Building: 'Building collision',
    MAP_FirstPerson_Collision_Loading_Off: 'Loading disabled',
  })
  const settings = newSettings()
  settings.MapEditor_ModelLoad_Collisions = true
  const info: Info = {
    serial: 0,
    hit_filter: 8,
    ready: true,
    viewport: true,
    selection: false,
    picking: false,
    point: null,
    validity: null,
    walking: null,
    message: null,
  }
  const status: Status = {
    building: false,
    failed: false,
    out_of_date: false,
    maps: 1,
    done: 1,
    total: 1,
    map_parts: 1,
    map_parts_filtered: 0,
    map_parts_fallback: 0,
    map_parts_missing: 0,
    map_triangles: 2,
    asset_placements: 0,
    asset_models: 0,
    asset_models_missing: 0,
    asset_triangles: 0,
    memory_bytes: 0,
    milliseconds: 1,
    errors: [],
  }
  const actions: string[] = []
  let finish!: () => void
  const pending = new Promise<void>((resolve) => (finish = resolve))
  const mock = mockBackend({
    'settings/get': () => settings,
    'map/first-person/status': () => info,
    'map/first-person/action': ({ action }) => {
      actions.push(action.kind)
      if (action.kind === 'Pick') info.picking = true
      if (action.kind === 'Exit') info.picking = false
      return info
    },
    'map/collision-world/status': () => status,
    'map/collision-world/build': async () => {
      status.building = true
      await pending
      status.building = false
      return status
    },
  })
  render(Panel, { of: FirstPerson, project: 3298 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await button('Pick spawn').click()
  await expect.element(page.getByText('Click to place the spawn')).toBeVisible()
  await button('Build collision').click()
  try {
    await expect.element(page.getByText('Building collision', { exact: true })).toBeVisible()
    await expect.element(page.getByText('Wait for the collision to finish')).toBeVisible()
    await expect.element(page.getByText('Click to place the spawn')).not.toBeInTheDocument()
    await expect.element(button('Cancel pick')).toBeEnabled()
    settings.MapEditor_ModelLoad_Collisions = false
    mock.emit({ kind: 'settings-changed', keys: ['MapEditor_ModelLoad_Collisions'] })
    await expect.element(page.getByText('Loading disabled', { exact: true })).toBeVisible()
    await button('Cancel pick').click()
    await expect.element(button('Pick spawn')).toBeDisabled()
    expect(actions).toContain('Exit')
  } finally {
    finish()
  }
  await expect.poll(() => actions.includes('Refresh')).toBe(true)
  expect(actions.filter((kind) => kind === 'Pick')).toHaveLength(1)
  await expect.element(button('Pick spawn')).toBeDisabled()
})
