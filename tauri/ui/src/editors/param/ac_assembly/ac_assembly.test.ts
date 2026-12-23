import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { AcDesign, AcNewDesign, AcPanel } from '../../../bindings/ed-param/ac_assembly'
import Panel from './Panel.test.svelte'

setTexts({ PARAM_AcAssembly_Coloring_Record: 'Record {0}', PARAM_AcAssembly_Extra_Color: 'Colour {0}' })

const color = (value: number): [number, number, number, number] => [value, 0, 0, 255]
const record = (value: number) => Array.from({ length: 10 }, (_, at) => color(value + at)) as AcDesign['records'][0]

const design: AcDesign = {
  id: 1200,
  file: '1200.design',
  isCompressed: true,
  assembleVersion: 5,
  acName: 'LOADER 4',
  dataName: null,
  parts: [
    { slot: 9, name: 'R-Arm', param: 'EquipParamWeapon', id: 100, row: { row: 31, name: 'Rifle' } },
    { slot: 0, name: 'Head', param: 'EquipParamProtector', id: 7, row: null },
    { slot: 6, name: 'FCS', param: 'EquipParamFcs', id: -1, row: null },
  ],
  others: [{ slot: 12, value: 299300 }],
  records: Array.from({ length: 14 }, (_, at) => record(at * 10)),
}
const create: AcNewDesign = {
  isLinked: false,
  id: '1501',
  problem: null,
  existing: null,
  template: { id: 1200, label: '1200: LOADER 4', error: null },
}
const row = { row: 11, id: 1200, name: 'Raven', assemDataId: 1200 }
const refuse = (message: string) => () => {
  throw new ApiError({ code: 'Invalid', message, details: null })
}

async function setup(change: Partial<AcPanel> = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'param/ac-assembly/designs': [
      { id: 1000, cells: ['1000', 'Nightfall'] },
      { id: 1200, cells: ['1200', 'LOADER 4'] },
    ],
    'param/ac-assembly/parts': [
      { id: 31, cells: ['100', 'Rifle'] },
      { id: 32, cells: ['200', 'Blade'] },
    ],
  })
  const panel: AcPanel = {
    isAvailable: true,
    isLoaded: true,
    isUnsaved: false,
    row,
    create: null,
    design,
    error: null,
    version: 1,
    docs: [7],
    ...change,
  }
  const mock = mockBackend({
    ...lists.handlers,
    'param/ac-assembly/panel': () => panel,
    'param/ac-assembly/create': () => ({ docs: [], ids: 'All', reveal: null }),
    'param/ac-assembly/link': () => null,
    'param/ac-assembly/rename': () => null,
    'param/ac-assembly/part': () => null,
    'param/ac-assembly/fill': () => null,
    'param/ac-assembly/color': () => null,
    'param/ac-assembly/copy-record': () => null,
    'live/cancel': () => null,
    'project/navigate': () => null,
    ...more,
  })
  const page = await render(Panel)
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return {
    mock,
    page,
    panel,
    sent,
    changed: () => mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 2, change: 'Selection' }),
    button: (name: string | RegExp) => page.getByRole('button', { name, exact: true }),
    field: (name: string) => page.getByRole('textbox', { name, exact: true }),
  }
}

test('the designs are read when the tool is shown, and again after the params were', async () => {
  let loads = 0
  const { page, panel, changed } = await setup(
    { isLoaded: false, row: null, design: null },
    {
      'param/ac-assembly/load': () => {
        if (++loads === 1) refuse('no binder')()
        panel.isLoaded = true
        return null
      },
    },
  )
  await expect.element(page.getByText('no binder')).toBeVisible()
  // Not again by itself
  changed()
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect(loads).toBe(1)
  await page.getByRole('button', { name: 'EDITOR_Fault_Retry' }).click()
  await expect.element(page.getByText('PARAM_AcAssembly_Select_Row')).toBeVisible()
  panel.isLoaded = false
  changed()
  await vi.waitFor(() => expect(loads).toBe(3))
  await expect.element(page.getByText('PARAM_AcAssembly_Select_Row')).toBeVisible()
})

test('other games have no designs', async () => {
  const { page, mock } = await setup({ isAvailable: false, isLoaded: false })
  await expect.element(page.getByText('PARAM_AcAssembly_Other_Game')).toBeVisible()
  expect(mock.calls.map((call) => call.name)).not.toContain('param/ac-assembly/load')
})

test('a design is made from another one', async () => {
  const { page, sent, button, field } = await setup({ design: null, create })
  await expect.element(field('PARAM_AcAssembly_New_ID')).toHaveValue('1501')
  await button('PARAM_AcAssembly_Template: 1200: LOADER 4').click()
  await page.getByRole('button', { name: '1000 Nightfall' }).click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/panel').at(-1)).toMatchObject({ template: 1000 }))

  // The click on the button leaves the field
  await field('PARAM_AcAssembly_New_ID').fill('77')
  await button('PARAM_AcAssembly_Create').click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/create')).toEqual([{ row: 11, template: 1200, id: '77' }]))
  expect(sent('param/ac-assembly/panel').at(-1)).toEqual({ view: 2, typed: { row: 11, id: '77' }, template: 1000 })
})

test('a new design can need another ID, or be there already', async () => {
  const { page, panel, sent, button, field, changed } = await setup({
    design: null,
    create: { ...create, problem: 'too low' },
  })
  await expect.element(page.getByRole('alert')).toHaveTextContent('too low')
  await expect.element(button('PARAM_AcAssembly_Create')).toHaveAttribute('aria-disabled', 'true')
  panel.create = { ...create, id: '1200', existing: '1200: LOADER 4' }
  changed()
  await button('PARAM_AcAssembly_Link').click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/link')).toEqual([{ row: 11, id: '1200' }]))
  // The row names a design that isn't there
  panel.create = { ...create, isLinked: true, id: '800' }
  changed()
  await expect.element(page.getByText('PARAM_AcAssembly_No_Design')).toBeVisible()
  expect(field('PARAM_AcAssembly_New_ID').query()).toBeNull()
  await button('PARAM_AcAssembly_Create').click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/create')).toEqual([{ row: 11, template: 1200, id: '800' }]))
})

test('names', async () => {
  const { page, field, sent, mock } = await setup()
  expect(field('PARAM_AcAssembly_DataName').query()).toBeNull()
  await field('PARAM_AcAssembly_AcName').fill('NIGHTFALL')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(sent('param/ac-assembly/rename')).toEqual([{ design: 1200, name: 'AcName', text: 'NIGHTFALL' }]),
  )
  mock.use({ 'param/ac-assembly/rename': refuse('too long') })
  await field('PARAM_AcAssembly_AcName').fill('X')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('too long')).toBeVisible()
})

test('parts are typed, picked and emptied', async () => {
  const { page, field, button, sent } = await setup()
  const last = () => sent('param/ac-assembly/part').at(-1)
  await field('Head').fill('20')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(last()).toEqual({ design: 1200, slot: 0, value: '20' }))

  await button('R-Arm: Rifle').click()
  await page.getByRole('button', { name: '200 Blade' }).click()
  await vi.waitFor(() => expect(last()).toEqual({ design: 1200, slot: 9, value: '200' }))
  expect(page.getByRole('dialog').query()).toBeNull()

  // By the keyboard: the search, then the list
  await button('R-Arm: Rifle').click()
  await userEvent.keyboard('i')
  await vi.waitFor(() =>
    expect(sent('list/refresh').at(-1)).toMatchObject({ args: { slot: 9, search: 'i', current: 31 } }),
  )
  await userEvent.keyboard('{ArrowDown}')
  await userEvent.keyboard('{Home}')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(last()).toEqual({ design: 1200, slot: 9, value: '100' }))

  await button('FCS: PARAM_AcAssembly_Empty').click()
  await page.getByRole('dialog').getByRole('button', { name: 'PARAM_AcAssembly_Empty' }).click()
  await vi.waitFor(() => expect(last()).toEqual({ design: 1200, slot: 6, value: '-1' }))

  await page.getByText('PARAM_AcAssembly_Other_Slots').click()
  await field('PARAM_AcAssembly_Slot_Index').fill('5')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(last()).toEqual({ design: 1200, slot: 12, value: '5' }))

  await button('PARAM_AcAssembly_Fill_From_Row').click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/fill')).toEqual([{ design: 1200, row: 11 }]))
})

test('a part that is refused says why', async () => {
  const { page, button } = await setup({}, { 'param/ac-assembly/part': refuse('no room') })
  await button('R-Arm: Rifle').click()
  await page.getByRole('button', { name: '200 Blade' }).click()
  await expect.element(page.getByRole('alert')).toHaveTextContent('no room')
})

test('from a part to its row', async () => {
  const { button, sent } = await setup()
  await button('R-Arm: PARAM_AcAssembly_Go_To_Row').click()
  await button('R-Arm: Rifle').click({ button: 'middle' })
  const command = 'param/select/new/EquipParamWeapon/100'
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual([command, command]))
  await expect.element(button('Head: PARAM_AcAssembly_Go_To_Row')).toHaveAttribute('aria-disabled', 'true')
})

test('colours', async () => {
  const { page, button, sent } = await setup()
  await page.getByText('Record 3').click()
  const swatch = button('PARAM_AcAssembly_Color_Sub: #1F0000FF')
  await swatch.click()
  await page.getByRole('slider', { name: 'KIT_Color_Hue' }).fill('240')
  const place = { design: 1200, record: 3, color: 1 }
  const value = [0, 0, 31, 255]
  await vi.waitFor(() => expect(sent('param/ac-assembly/color')).toEqual([{ ...place, value, live: true }]))
  await userEvent.keyboard('{Escape}')
  await vi.waitFor(() => expect(sent('live/cancel')).toEqual([{ editor: 'param', view: 0 }]))

  await page.getByText('PARAM_AcAssembly_Extra_Colors').click()
  await button('Colour 3: #270000FF').click()
  await page.getByRole('textbox', { name: 'KIT_Color_Hex' }).fill('#01020304')
  await userEvent.keyboard('{Enter}')
  await userEvent.click(page.getByText('PARAM_AcAssembly_Hint'))
  await vi.waitFor(() =>
    expect(sent('param/ac-assembly/color').at(-1)).toEqual({
      ...place,
      color: 9,
      value: [1, 2, 3, 4],
      live: false,
    }),
  )
  await button('PARAM_AcAssembly_Copy_Record_To_All').click()
  await vi.waitFor(() => expect(sent('param/ac-assembly/copy-record')).toEqual([{ design: 1200, record: 3 }]))
})

test('its own save', async () => {
  const error = { code: 'Io' as const, message: 'in use', details: null }
  const { page, panel, mock, button } = await setup(
    {},
    {
      'param/ac-assembly/save': () => ({ saved: [], failed: [{ name: 'asmparam', error }], warnings: [] }),
    },
  )
  await expect.element(button('PARAM_AcAssembly_Save')).toHaveAttribute('aria-disabled', 'true')
  panel.isUnsaved = true
  mock.emit({ kind: 'files-changed', project: 1, unsaved: [] })
  await expect.element(page.getByRole('status')).toHaveTextContent('PARAM_AcAssembly_Unsaved')
  await button('PARAM_AcAssembly_Save').click()
  await expect.element(page.getByText('asmparam', { exact: true })).toBeVisible()
  await expect.element(page.getByText('in use')).toBeVisible()
})

test('a design that cannot be read, or has no paint', async () => {
  const { page, panel, changed } = await setup({ design: null, error: 'damaged file' })
  await expect.element(page.getByText('damaged file')).toBeVisible()
  panel.error = null
  panel.design = { ...design, records: [], acName: null }
  changed()
  await expect.element(page.getByText('PARAM_AcAssembly_Header_Parts')).toBeVisible()
  expect(page.getByText('PARAM_AcAssembly_Header_Coloring').query()).toBeNull()
  expect(page.getByText('PARAM_AcAssembly_Header_Names').query()).toBeNull()
})
