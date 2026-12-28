import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { GparamFieldInfo, GparamPanel } from '../../../bindings/ed-gparam/ui'
import Panel from './Panel.test.svelte'
import './panels'
import { listOutdated } from './shared.svelte'

setTexts({ GPARAM_FileList_Copy_As_Title: 'Copy {0}' })

const none = { text: '', exact: false }
const shown: GparamPanel = {
  file: { row: 21, name: 'm10', path: '/param/m10.gparam', isInProject: true, isInGame: true },
  doc: 7,
  error: null,
  group: { id: 31, key: 'fog', name: 'Fog', count: 2 },
  field: { id: 41, key: 'color', name: 'Color', count: 2 },
  rows: [51],
  active: 51,
  hasTimeOfDay: true,
  searches: { files: none, groups: none, fields: none, values: none },
  duplicateOffset: 5,
  hasBinders: false,
  docs: [7],
  version: 1,
}
const info: GparamFieldInfo = {
  field: 41,
  typeName: 'Float',
  description: 'How far',
  options: [{ value: '1', name: 'On' }],
  widget: { kind: 'Number', step: 0.1 },
  duplicate: { id: 6, timeOfDay: '12' },
}

type Which = 'files' | 'groups' | 'fields' | 'values'
async function setup(which: Which, change: Partial<GparamPanel> = {}, more: MockHandlers = {}, cells = ['1.5']) {
  const lists = fakeLists({
    'gparam/files': [
      { id: 21, cells: ['m10*', 'Estate', 'm10', '/param/m10.gparam'] },
      { id: 22, cells: ['m11', '', 'm11', '/param/m11.gparam'] },
    ],
    'gparam/groups': [{ id: 31, cells: ['Fog', 'fog', 'About fog'], vanilla: 'Modified' }],
    'gparam/fields': [{ id: 41, cells: ['[0] Color', 'color', '', 'Color'] }],
    'gparam/values': [
      { id: 51, cells: ['Row 0', '5', '12', ...cells] },
      { id: 52, cells: ['Row 1', '9', '0', ...cells] },
    ],
  })
  lists.selected.add(51)
  lists.active = 51
  const mock = mockBackend({
    ...lists.handlers,
    'gparam/view': () => ({ ...shown, ...change }),
    'gparam/viewport/fields': () => [['fog', 'color']],
    'gparam/field/info': () => info,
    'gparam/files/status-version': () => 1,
    'gparam/view/search': () => null,
    'gparam/view/duplicate-offset': () => null,
    'gparam/values/duplicate': () => null,
    'gparam/values/delete': () => null,
    'gparam/values/add-first': () => null,
    'gparam/groups/missing': () => [
      { id: 'sky', name: 'Sky' },
      { id: 'sea', name: 'Sea' },
    ],
    'gparam/groups/add': () => null,
    'props/edit': () => null,
    'props/live': () => null,
    'settings/get': () => ({ GparamEditor_Value_List_Display_Information_Column: true }),
    ...more,
  })
  const page = await render(Panel, { which })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, row: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

test('only what a list shows makes it outdated', () => {
  const outdated = listOutdated(1, () => 0)
  const change = { kind: 'view-changed', project: 1, editor: 'gparam', view: 0 } as const
  expect(outdated({ ...change, change: 'Filter' }, [])).toBe('list')
  expect(outdated({ ...change, change: 'Selection' }, [])).toBe('rows')
  expect(outdated({ ...change, view: 1, change: 'Active' }, [])).toBeUndefined()
  expect(outdated({ kind: 'files-changed', project: 1, unsaved: [] }, [])).toBe('rows')
})

test('a file that is not open is read once', async () => {
  const { sent, page } = await setup(
    'groups',
    { doc: null, group: null, field: null },
    {
      'gparam/view/open-file': () => new Promise(() => {}),
    },
  )
  await expect.element(page.getByText('GPARAM_File_Opening')).toBeVisible()
  await vi.waitFor(() => expect(sent('gparam/view/open-file')).toEqual([{ view: 0 }]))
})

test('why a file cannot be opened', async () => {
  const { sent, page } = await setup('groups', { doc: null, group: null, field: null, error: 'It is broken' })
  await expect.element(page.getByText('It is broken')).toBeVisible()
  expect(sent('gparam/view/open-file')).toEqual([])
})

test('searching with the box for whole texts', async () => {
  const { sent, page } = await setup('files')
  await page.getByRole('search').getByRole('textbox').fill('m1')
  await vi.waitFor(() =>
    expect(sent('gparam/view/search')).toEqual([{ view: 0, list: 'Files', search: { text: 'm1', exact: false } }]),
  )
})

test('the file list keeps the alias length preference while aliases are hidden', async () => {
  const settings = { GparamEditor_File_List_Display_Aliases: true, GparamEditor_File_List_Truncate_Aliases: false }
  const { mock, page, sent } = await setup(
    'files',
    {},
    {
      'settings/get': () => ({ ...settings }),
      'settings/set': ({ values }) => {
        Object.assign(settings, values)
        mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
        return null
      },
    },
  )
  const alias = page.getByText('Estate')
  const options = page.getByRole('button', { name: /GPARAM_List_Options/ })
  const toggle = screen.getByRole('menuitemcheckbox', { name: 'EDITOR_Alias_Truncate' })
  await expect.element(alias).toHaveClass('wrap')
  await options.click()
  await toggle.click()
  await expect.element(alias).toHaveClass('cut')
  expect(sent('settings/set')).toEqual([{ values: { GparamEditor_File_List_Truncate_Aliases: true } }])
  await screen.getByRole('menuitemcheckbox', { name: 'GPARAM_FileList_Alias_Toggle_Show' }).click()
  await expect.element(toggle).toHaveAttribute('aria-disabled', 'true')
  await expect.element(toggle).toHaveAttribute('aria-checked', 'true')
})

test('copying a file under another name', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'It is there already', details: null })
  }
  const { sent, row } = await setup('files', {}, { 'gparam/file/copy-as': refuse })
  await row('m10').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Copy_As_Header/ }).click()
  const dialog = screen.getByRole('dialog', { name: 'Copy m10' })
  await dialog.getByRole('textbox').fill('m12')
  await dialog.getByRole('button', { name: 'GPARAM_FileList_Context_Copy_As_Header' }).click()
  await vi.waitFor(() =>
    expect(sent('gparam/file/copy-as')).toEqual([{ view: 0, path: '/param/m10.gparam', name: 'm12' }]),
  )
  await expect.element(dialog.getByText('It is there already')).toBeVisible()
})

test('adding some of the missing groups', async () => {
  const { sent, page } = await setup('groups')
  await page.getByRole('button', { name: 'GPARAM_GroupList_Groups_To_Add_Header' }).click()
  const dialog = screen.getByRole('dialog')
  await dialog.getByRole('checkbox', { name: /Toggle_All/ }).click()
  await dialog.getByRole('checkbox', { name: 'Sky' }).click()
  await dialog.getByRole('button', { name: 'GPARAM_GroupList_Context_Add_Header' }).click()
  await vi.waitFor(() => expect(sent('gparam/groups/add')).toEqual([{ view: 0, ids: ['sea'] }]))
})

const target = (row: number) => ({ source: 'gparam/value', objects: [row] })
const history = { editor: 'gparam', view: 0 }

test('a value is edited in the list', async () => {
  const { sent, row, page } = await setup('values')
  const field = row('Row 1').getByRole('textbox').nth(2)
  await field.fill('2.5')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('props/edit')).toEqual([
      { target: target(52), history, edit: { kind: 'Set', path: 'Value', text: ['2.5'] } },
    ]),
  )
  await expect.element(page.getByText('How far')).toBeVisible()
  await expect.element(page.getByText('1 - On')).toBeVisible()
})

test('a refusal is shown at its row', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Invalid', message: 'Not a number', details: null })
  }
  const { row } = await setup('values', {}, { 'props/edit': refuse })
  await row('Row 1').getByRole('textbox').first().fill('x')
  await userEvent.keyboard('{Enter}')
  await expect.element(row('Row 1').getByText('Not a number')).toBeVisible()
  expect(row('Row 0').getByText('Not a number').query()).toBeNull()
})

test('the dialog of Duplicate', async () => {
  const { sent, row } = await setup('values')
  await row('Row 0').getByText('Row 0').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Duplicate_Header/ }).click()
  const dialog = screen.getByRole('dialog', { name: 'GPARAM_ValueList_Context_Duplicate_Header' })
  await expect.element(dialog.getByRole('textbox').first()).toHaveValue('6')
  await dialog.getByRole('textbox').nth(1).fill('8')
  await dialog.getByRole('button', { name: 'GPARAM_ValueList_Context_Duplicate_Header' }).click()
  await vi.waitFor(() =>
    expect(sent('gparam/values/duplicate')).toEqual([{ view: 0, to: { id: '6', time_of_day: '8' } }]),
  )
  expect(sent('gparam/view/duplicate-offset')).toEqual([{ view: 0, offset: 5 }])
})

test('hue, saturation and value', async () => {
  const hsv = { ...info, widget: { kind: 'Custom' as const, name: 'gparam-hsv', data: null } }
  const { sent, row } = await setup('values', {}, { 'gparam/field/info': () => hsv }, ['1', '0', '0', '0.5'])
  const field = (at: number) =>
    row('Row 0')
      .getByRole('textbox')
      .nth(at + 2)
  await expect.element(field(3)).toHaveValue('0.5')
  await field(0).fill('120')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('props/edit')).toEqual([
      { target: target(51), history, edit: { kind: 'Set', path: 'Value', text: ['0', '1', null, null] } },
    ]),
  )
})
