import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { GparamLoaded, GparamTransferCheck } from '../../../bindings/ed-gparam/transfer'
import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Panel from '../ui/Panel.test.svelte'
import { describeModes } from './modes'

setTexts({ GPARAM_Transfer_Panel_Items_Header: 'Items ({0})' })
let id = 0
beforeEach(() => void id++)

const none = { text: '', exact: false }
const shown: GparamPanel = {
  file: { row: 21, name: 'm10', path: '/param/m10.gparam', isInProject: true, isInGame: true },
  doc: 7,
  error: null,
  group: { id: 31, key: 'fog', name: 'Fog', count: 1 },
  field: { id: 41, key: 'near/far', name: 'Near', count: 1 },
  rows: [51],
  active: 51,
  hasTimeOfDay: true,
  searches: { files: none, groups: none, fields: none, values: none },
  duplicateOffset: 5,
  hasBinders: false,
  docs: [7],
  version: 1,
}
const fine: GparamTransferCheck = { error: null, warning: null, description: 'Adds 1 value(s)', question: null }

type Which = 'files' | 'groups' | 'fields' | 'values' | 'transfer'
interface Case {
  panel?: Partial<GparamPanel>
  loaded?: Partial<GparamLoaded>
  check?: Partial<GparamTransferCheck>
  handlers?: MockHandlers
}

async function setup(which: Which, { panel, loaded, check, handlers }: Case = {}) {
  const lists = fakeLists({
    'gparam/files': [{ id: 21, cells: ['m10', '', 'm10', '/param/m10.gparam'] }],
    'gparam/groups': [{ id: 31, cells: ['Fog', 'fog', ''] }],
    'gparam/fields': [{ id: 41, cells: ['[0] Near', 'near', '', 'Near'] }],
    'gparam/values': [{ id: 51, cells: ['Row 0', '5', '12', '1.5'] }],
    'gparam/transfer/items': [{ id: 61, cells: ['5 (12:00): 1.5'] }],
  })
  const settings: Partial<Settings> = { GparamEditor_Transfer_Values_Mode: 1 }
  let held: GparamLoaded | null = null
  const mock = mockBackend({
    ...lists.handlers,
    'gparam/view': () => ({ ...shown, ...panel }),
    'gparam/field/info': () => null,
    'gparam/files/status-version': () => 1,
    'gparam/transfer/load': () =>
      (held = { id, kind: 'Values', description: 'Values: 1\nFrom: m10', items: 1, ...loaded }),
    'gparam/transfer/loaded': () => held,
    'gparam/transfer/check': () => ({ ...fine, ...check }),
    'gparam/transfer/apply': () => 'Added 1 value(s)',
    'gparam/transfer/clear': () => ((held = null), null),
    'gparam/transfer/copy': () => 'Copied',
    'gparam/transfer/export': () => 'Exported',
    'gparam/transfer/copy-loaded': () => 'Copied',
    'gparam/transfer/save-loaded': () => 'Exported',
    'platform/pick-file': () => '/values.json',
    'platform/pick-save-path': () => '/new.json',
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    ...handlers,
  })
  const page = await render(Panel, { which })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => screen.getByRole('button', { name, exact: true })
  return { page, sent, button, mock }
}

const choose = async (label: string, option: string) => {
  await screen.getByRole('combobox', { name: new RegExp(label) }).click()
  await screen.getByRole('option', { name: option }).click()
}

test('copying what each list has', async () => {
  for (const [which, kind] of [
    ['files', 'Gparam'],
    ['groups', 'Group'],
    ['fields', 'Field'],
    ['values', 'Values'],
  ] as const) {
    const { page, sent, button } = await setup(which)
    await button(`GPARAM_Transfer_Copy_Action_${kind}`).click()
    await vi.waitFor(() => expect(sent('gparam/transfer/copy')).toEqual([{ view: 0, kind }]))
    await page.unmount()
  }
})

test('nothing can be copied without a selection, or pasted without a file', async () => {
  const { page, button } = await setup('values', { panel: { rows: [] } })
  await expect.element(button('GPARAM_Transfer_Copy_Action_Values')).toBeDisabled()
  await expect.element(button('GPARAM_Transfer_Paste_Action')).toBeEnabled()
  await page.unmount()
  const without = await setup('files', { panel: { doc: null } })
  await expect.element(without.button('GPARAM_Transfer_Copy_Action_Gparam')).toBeDisabled()
  await expect.element(without.button('GPARAM_Transfer_Paste_Action')).toBeDisabled()
})

test('pasting with the modes of the settings', async () => {
  const { sent, button } = await setup('values')
  await button('GPARAM_Transfer_Paste_Action').click()
  await vi.waitFor(() => expect(sent('gparam/transfer/apply')).toEqual([{ view: 0, place: 'Paste', id, mode: null }]))
  expect(sent('gparam/transfer/load')).toEqual([{ view: 0, place: 'Paste', from: { kind: 'Clipboard' } }])
})

test('replacing a file asks first', async () => {
  const { sent, button } = await setup('files', { loaded: { kind: 'Gparam' }, check: { question: 'Replace m10?' } })
  await button('GPARAM_Transfer_Paste_Action').click()
  await expect.element(screen.getByText('Replace m10?')).toBeVisible()
  await button('GPARAM_Transfer_Confirm_Cancel').click()
  await expect.element(screen.getByText('Replace m10?')).not.toBeInTheDocument()
  expect(sent('gparam/transfer/apply')).toEqual([])
  await button('GPARAM_Transfer_Paste_Action').click()
  await button('GPARAM_Transfer_Confirm_Apply').click()
  await vi.waitFor(() => expect(sent('gparam/transfer/apply')).toHaveLength(1))
})

test('what does not fit is not pasted', async () => {
  const { sent, button } = await setup('values', { check: { error: 'Select a field first', description: null } })
  await button('GPARAM_Transfer_Paste_Action').click()
  await vi.waitFor(() => expect(sent('gparam/transfer/check')).toHaveLength(1))
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect(sent('gparam/transfer/apply')).toEqual([])
})

test('Paste Special with another mode, which Paste uses from then on', async () => {
  const { page, sent, button } = await setup('values')
  await page.getByText('Row 0').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'GPARAM_Transfer_Paste_Special_Action' }).click()
  const dialog = screen.getByRole('dialog', { name: 'GPARAM_Transfer_Paste_Special_Title' })
  await expect.element(dialog.getByText(/From: m10/)).toBeVisible()
  await expect.element(dialog.getByRole('combobox', { name: /ReplaceSelection/ })).toBeVisible()
  await choose('GPARAM_Transfer_Paste_Special_Mode_Header', 'GPARAM_Transfer_Mode_Values_ReplaceById')
  await vi.waitFor(() => expect(sent('gparam/transfer/check').at(-1)).toEqual({ view: 0, place: 'Paste', mode: 2 }))
  expect(sent('settings/set')).toEqual([])
  await dialog.getByRole('checkbox', { name: 'GPARAM_Transfer_Paste_Special_Save_Default' }).click()
  await button('GPARAM_Transfer_Paste_Special_Apply').click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('gparam/transfer/apply')).toEqual([{ view: 0, place: 'Paste', id, mode: 2 }])
  expect(sent('settings/set')).toEqual([{ values: { GparamEditor_Transfer_Values_Mode: 2 } }])
})

test('Import shows what is in the file, and Cancel forgets it', async () => {
  const { page, sent, button } = await setup('groups', { check: { error: 'No group' } })
  await page.getByRole('option', { name: /Fog/ }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'GPARAM_Transfer_Import_Action' }).click()
  const dialog = screen.getByRole('dialog', { name: 'GPARAM_Transfer_Import_Title' })
  await expect.element(dialog.getByRole('status')).toHaveTextContent('No group')
  await expect.element(button('GPARAM_Transfer_Paste_Special_Apply')).toBeDisabled()
  expect(sent('gparam/transfer/load')).toEqual([
    { view: 0, place: 'Paste', from: { kind: 'File', path: '/values.json' } },
  ])
  await button('GPARAM_Transfer_Paste_Special_Cancel').click()
  await vi.waitFor(() => expect(sent('gparam/transfer/clear')).toEqual([{ view: 0, place: 'Paste' }]))
})

test('Export suggests a name that a file can have', async () => {
  const { page, sent } = await setup('fields')
  await page.getByRole('option', { name: /Near/ }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'GPARAM_Transfer_Export_Action_Field' }).click()
  await vi.waitFor(() =>
    expect(sent('gparam/transfer/export')).toEqual([{ view: 0, kind: 'Field', path: '/new.json' }]),
  )
  expect(sent('platform/pick-save-path')).toMatchObject([{ fileName: 'near_far.json' }])
})

test('the tool keeps what was loaded for several targets', async () => {
  const { sent, button } = await setup('transfer')
  await expect.element(screen.getByText('GPARAM_Transfer_Panel_No_Data')).toBeVisible()
  await expect.element(button('GPARAM_Transfer_Panel_Clear')).toBeDisabled()
  await button('GPARAM_Transfer_Panel_Load_File').click()
  await expect.element(screen.getByText(/From: m10/)).toBeVisible()
  await expect
    .element(screen.getByRole('listbox', { name: 'Items (1)' }).getByRole('option'))
    .toHaveTextContent('5 (12:00): 1.5')
  await expect.element(screen.getByRole('status')).toHaveTextContent('Adds 1 value(s)')
  await choose('GPARAM_Transfer_Panel_Mode_Header', 'GPARAM_Transfer_Mode_Values_InsertAfter')
  await vi.waitFor(() => expect(sent('settings/set')).toEqual([{ values: { GparamEditor_Transfer_Values_Mode: 0 } }]))
  for (const times of [1, 2]) {
    await button('GPARAM_Transfer_Panel_Apply').click()
    await vi.waitFor(() => expect(sent('gparam/transfer/apply')).toHaveLength(times))
  }
  await button('GPARAM_Transfer_Panel_Save').click()
  await vi.waitFor(() =>
    expect(sent('gparam/transfer/save-loaded')).toEqual([{ view: 0, place: 'Tool', path: '/new.json' }]),
  )
  await button('GPARAM_Transfer_Panel_Copy_Json').click()
  await vi.waitFor(() => expect(sent('gparam/transfer/copy-loaded')).toHaveLength(1))
  await button('GPARAM_Transfer_Panel_Clear').click()
  await expect.element(screen.getByText('GPARAM_Transfer_Panel_No_Data')).toBeVisible()
})

test('the tool says why something could not be read', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'The clipboard is empty', details: null })
  }
  const { button } = await setup('transfer', { handlers: { 'gparam/transfer/load': refuse } })
  await button('GPARAM_Transfer_Panel_Load_Clipboard').click()
  await expect.element(screen.getByText('The clipboard is empty')).toBeVisible()
})

test('what Paste does with each kind', () => {
  expect(describeModes({ GparamEditor_Transfer_File_Mode: 1 }).split('\n')).toEqual([
    'GPARAM_Transfer_Kind_Gparam: GPARAM_Transfer_Mode_File_Merge',
    'GPARAM_Transfer_Kind_Group: GPARAM_Transfer_Mode_Keyed_MatchKey',
    'GPARAM_Transfer_Kind_Field: GPARAM_Transfer_Mode_Keyed_MatchKey',
    'GPARAM_Transfer_Kind_Values: GPARAM_Transfer_Mode_Values_InsertAfter',
  ])
})
