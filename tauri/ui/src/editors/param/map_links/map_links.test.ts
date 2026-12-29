import { expect, test } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { MapPattern, RandomSlots, RowPlacement } from '../../../bindings/ed-map/param-links'
import Page from '../references/Page.test.svelte'
import MapLink from './MapLink.svelte'
import MapPatternPage from './MapPattern.svelte'
import Placement from './Placement.svelte'
import RandomAppear from './RandomAppear.svelte'

setTexts({
  PARAM_RandomAppear_Count: '{0} of {1} slots',
  PARAM_RandomAppear_Slot_TT: 'Slot {0}',
  PARAM_RandomAppear_Duplicate_ID: '{0} rows have ID {1}',
  PARAM_RandomAppear_Make_Complement_Taken_TT: 'ID {0} is taken',
  PARAM_MapPlacement_No_Region_Log: 'No region {0} in {1}',
  PARAM_MapPlacement_Region_Found: 'Region {0} in {1}',
  PARAM_MapPlacement_Base: 'Base {0}{1}, variation {2}',
  PARAM_MapPlacement_Variation_Count: '{0} objects',
  PARAM_MapPattern_Clone_Taken: 'Pattern {0} exists',
})

const setup = (handlers: MockHandlers) => {
  const mock = mockBackend({ 'project/navigate': () => null, 'map/session-parts': () => null, ...handlers })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, sent }
}

const slots = (change: Partial<RandomSlots> = {}): RandomSlots => ({
  docs: [7],
  param: 'RandomAppearParam',
  row: 40,
  id: 100,
  slots: Array.from({ length: 100 }, (_, slot) => slot >= 30),
  sameId: 1,
  otherHalf: null,
  freeId: 101,
  ...change,
})

test('the slots of a row are set in a grid', async () => {
  let shown = slots({ sameId: 2 })
  const { mock, sent } = setup({
    'map/random-appear': () => shown,
    'map/random-appear/is-taken': ({ id }) => id === 105,
    'map/random-appear/change': () => null,
    'map/random-appear/add-other-half': () => null,
  })
  const screen = await render(Page, { shown: RandomAppear, given: { view: 0 } })
  await expect.element(screen.getByText('70 of 100 slots')).toBeVisible()
  await expect.element(screen.getByText(/2 rows have ID 100/)).toBeVisible()

  await screen.getByRole('checkbox', { name: 'Slot 29' }).click()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(screen.getByRole('checkbox', { name: 'Slot 39' })).toHaveFocus()
  await userEvent.keyboard(' ')
  await screen.getByRole('button', { name: 'PARAM_RandomAppear_Invert' }).click()
  expect(sent('map/random-appear/change')).toEqual([
    { row: 40, change: { One: { slot: 29, on: true } } },
    { row: 40, change: { One: { slot: 39, on: false } } },
    { row: 40, change: 'Invert' },
  ])

  // An ID that a row has can't be used
  const make = screen.getByRole('button', { name: 'PARAM_RandomAppear_Make_Complement' })
  const field = screen.getByRole('textbox', { name: 'PARAM_RandomAppear_Complement_ID' })
  await expect.element(field).toHaveValue('101')
  await field.fill('105')
  await userEvent.keyboard('{Enter}')
  await expect.element(make).toHaveAttribute('aria-disabled', 'true')
  await field.fill('106')
  await userEvent.keyboard('{Enter}')
  await expect.element(make).not.toHaveAttribute('aria-disabled', 'true')
  await make.click()
  expect(sent('map/random-appear/add-other-half')).toEqual([{ view: 0, row: 40, id: 106 }])

  shown = slots({ otherHalf: { id: 106, name: 'Other half' } })
  mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version: 9, docs: [7], ids: 'All' })
  await screen.getByRole('button', { name: '106 Other half' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['param/select/-1/RandomAppearParam/106'])
})

test('the objects that use a row are listed after a scan', async () => {
  let isScanned = false
  const appearance = { variation: -1, alsoPlus10: false, randomAppear: 100 }
  const part = { map: 'm60_44_36_00', name: 'c0000_9000', class: 'Enemy', entityId: 12, appearance, scenario: null }
  const { sent } = setup({
    'map/random-appear': () => slots(),
    'map/random-appear/is-taken': () => false,
    'map/session-parts': () => (isScanned ? { scannedAt: 0, parts: [part] } : null),
    'map/session-parts/scan': () => {
      isScanned = true
      return null
    },
  })
  const screen = await render(Page, { shown: RandomAppear, given: { view: 0 } })
  await screen.getByRole('button', { name: 'PARAM_RandomAppear_Scan' }).click()
  await screen.getByRole('button', { name: 'm60_44_36_00: c0000_9000 (12)' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['map/select/m60_44_36_00/c0000_9000/Part'])
  await expect.element(screen.getByRole('button', { name: 'PARAM_RandomAppear_Rescan' })).toBeVisible()
})

test('without the Map Editor nobody can look for the objects', async () => {
  setup({
    'map/random-appear': () => slots(),
    'map/random-appear/is-taken': () => false,
    'map/session-parts': () => {
      throw new ApiError({ code: 'NotLoaded', message: 'no maps', details: null })
    },
  })
  const screen = await render(Page, { shown: RandomAppear, given: { view: 0 } })
  await expect.element(screen.getByText('70 of 100 slots')).toBeVisible()
  await expect.element(screen.getByText('PARAM_RandomAppear_Used_By')).not.toBeInTheDocument()
  // And a param without slots has no panel
  setup({ 'map/random-appear': () => null })
  const other = await render(Page, { shown: RandomAppear, given: { view: 1 } })
  expect(other.container.querySelector('section')).toBeNull()
})

const attach = {
  row: 50,
  label: '1 Lake',
  tile: 'm60_44_36_00',
  entityId: 7000,
  tiles: ['m60_11_09_02'],
  region: null,
  isMissing: false,
}

test('a site leads to its region and its base', async () => {
  const site: RowPlacement = {
    docs: [7],
    attachId: 1,
    isSite: true,
    attach,
    base: { map: 'm32_10_00_00', name: 'Fort', variation: 2, isThere: true, parts: null },
    scenario: null,
  }
  let region: { map: string; name: string } | null = { map: 'm60_11_09_02', name: 'attach' }
  const { sent } = setup({
    'map/placement': () => ({
      ...site,
      attach: { ...attach, region: sent('map/attach-point/find').length ? region : null },
    }),
    'map/attach-point/find': () => ({ entityId: 7000, tile: attach.tile, region }),
    'map/session-parts/scan': () => null,
  })
  const screen = await render(Page, { shown: Placement, given: { view: 0 } })
  await expect.element(screen.getByText('Base m32_10_00_00 (Fort), variation 2')).toBeVisible()
  await screen.getByRole('button', { name: 'PARAM_MapRef_Action_View_In_Map' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['map/select/m60_11_09_02/attach/Region'])
  await expect.element(screen.getByText('Region attach in m60_11_09_02')).toBeVisible()
  await screen.getByRole('button', { name: 'PARAM_MapPlacement_Preview_In_Place' }).click()
  await expect
    .poll(() => sent('project/navigate').slice(1))
    .toEqual(['map/placebase/m32_10_00_00/m60_11_09_02/attach', 'map/sessionpreview/m32_10_00_00/2'])
  // Without the region there is nowhere to go, as the project doesn't have the small tile either
  region = null
  await screen.getByRole('button', { name: 'PARAM_MapRef_Action_View_In_Map' }).click()
  await expect.poll(() => sent('map/attach-point/find')).toHaveLength(3)
  expect(sent('project/navigate')).toHaveLength(3)
})

test('a button appears when an item lot has a treasure', async () => {
  const { sent } = setup({
    'map/treasure/find': ({ row }) => (row === 9 ? { map: 'm10_00_00_00', part: 'AEG099_610_9000' } : null),
  })
  const data = { label: 'View in Map', tip: 'tip', command: null, row: 9 }
  const screen = await render(Page, { shown: MapLink, given: { data } })
  await screen.getByRole('button', { name: 'View in Map' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['map/select/m10_00_00_00/AEG099_610_9000/Part'])
  await screen.rerender({ given: { data: { ...data, row: 10 } } })
  await expect.poll(() => sent('map/treasure/find')).toHaveLength(3)
  await expect.element(screen.getByRole('button', { name: 'View in Map' })).not.toBeInTheDocument()
  await screen.rerender({ given: { data: { ...data, command: 'model/load/aeg099_060/Asset', row: null } } })
  await screen.getByRole('button', { name: 'View in Map' }).click()
  await expect.poll(() => sent('project/navigate')).toHaveLength(2)
})

test('an item lot follows its edited treasure and forgets missing targets on the same row', async () => {
  let part: string | null = 'old'
  const { mock, sent } = setup({
    'map/treasure/find': () => (part ? { map: 'm10_00_00_00', part } : null),
  })
  const data = { label: 'View in Map', tip: 'tip', command: null, row: 9 }
  const screen = await render(Page, { shown: MapLink, given: { data } })
  const button = screen.getByRole('button', { name: 'View in Map' })
  await expect.element(button).toBeVisible()
  part = 'new/place'
  await button.click()
  await expect.poll(() => sent('project/navigate')).toEqual(['map/select/m10_00_00_00/new/place/Part'])
  part = null
  await button.click()
  await expect.element(button).not.toBeInTheDocument()
  expect(sent('project/navigate')).toHaveLength(1)
  part = 'edited'
  mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version: 9, docs: [7], ids: 'All' })
  await expect.element(button).toBeVisible()
  part = null
  mock.emit({ kind: 'view-changed', project: 1, editor: 'map', view: 0, change: 'Closed' })
  await expect.element(button).not.toBeInTheDocument()
})

test('a click refreshes a treasure changed during lookup and cannot follow a previous row', async () => {
  let release = () => {}
  let wait = false
  let part = 'first'
  const { mock, sent } = setup({
    'map/treasure/find': async () => {
      const answer = { map: 'm10_00_00_00', part }
      if (wait)
        await new Promise<void>((resolve) => {
          release = resolve
        })
      return answer
    },
  })
  const data = { label: 'View in Map', tip: 'tip', command: null, row: 9 }
  const screen = await render(Page, { shown: MapLink, given: { data } })
  const button = screen.getByRole('button', { name: 'View in Map' })
  await expect.element(button).toBeVisible()
  wait = true
  await button.click()
  await expect.poll(() => sent('map/treasure/find')).toHaveLength(2)
  part = 'second'
  mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version: 9, docs: [7], ids: 'All' })
  wait = false
  release()
  const expected = ['map/select/m10_00_00_00/second/Part']
  await expect.poll(() => sent('project/navigate')).toEqual(expected)
  wait = true
  await button.click()
  await expect.poll(() => sent('map/treasure/find')).toHaveLength(4)
  wait = false
  await screen.rerender({ given: { data: { ...data, row: 10 } } })
  release()
  await expect.poll(() => sent('map/treasure/find')).toHaveLength(5)
  await expect.element(button).toBeVisible()
  expect(sent('project/navigate')).toEqual(expected)
})

test('a pattern shows its rows and is copied', async () => {
  const pattern: MapPattern = {
    docs: [7],
    shiftingEarth: '11 (Crater)',
    nightlord: null,
    playAreas: [{ param: 'LotResultPlayAreaParam', id: 1, text: 'playArea1 4' }],
    flags: [],
    sites: [
      {
        param: 'LotResultSmallBaseAndSpot',
        id: 5,
        attachId: 1,
        attach,
        baseId: 3210,
        base: { map: 'm32_10_00_00', name: 'Fort', variation: 2, isThere: true, parts: null },
        variation: 2,
      },
      { param: 'LotResultSmallBaseAndSpot', id: 6, attachId: 9, attach: null, baseId: 0, base: null, variation: 0 },
    ],
    manual: 0,
  }
  const patterns = [
    { id: 7, name: 'Rare' },
    { id: 20, name: '' },
  ]
  const { mock, sent } = setup({
    'map/patterns': () => ({ docs: [7], patterns: [...patterns] }),
    'map/pattern': () => pattern,
    'map/pattern/clone': ({ target }) => {
      patterns.push({ id: target, name: 'copy' })
      return null
    },
  })
  const screen = await render(Page, { shown: MapPatternPage, given: {} })
  await screen.getByRole('button', { name: '1: playArea1 4' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['param/select/-1/LotResultPlayAreaParam/1'])
  await screen.getByRole('button', { name: 'm32_10_00_00 Fort' }).click()
  await expect.poll(() => sent('project/navigate')[1]).toBe('map/sessionpreview/m32_10_00_00/2')
  await expect.element(screen.getByRole('button', { name: '9', exact: true })).toBeDisabled()

  const clone = screen.getByRole('button', { name: 'PARAM_MapPattern_Clone' })
  const field = screen.getByRole('textbox', { name: 'PARAM_MapPattern_Clone_Target' })
  await expect.element(field).toHaveValue('21')
  await field.fill('20')
  await userEvent.keyboard('{Enter}')
  await expect.element(clone).toHaveAttribute('aria-disabled', 'true')
  await field.fill('33')
  await userEvent.keyboard('{Enter}')
  await clone.click()
  await expect.poll(() => sent('map/pattern/clone')).toEqual([{ pattern: 7, target: 33 }])
  mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version: 9, docs: [7], ids: 'All' })
  // The copy is shown
  await expect.poll(() => sent('map/pattern').at(-1)).toEqual({ pattern: 33 })
  await expect.element(field).toHaveValue('34')
})
