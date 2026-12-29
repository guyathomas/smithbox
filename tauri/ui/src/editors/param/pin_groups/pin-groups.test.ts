import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { PinPreview } from '../../../bindings/ed-param/pin_groups'
import Panel from './Panel.test.svelte'

setTexts({
  PARAM_PinGroups_Header_Param_Groups: 'Param Groups',
  PARAM_PinGroups_Header_Row_Groups: 'Row Groups',
  PARAM_PinGroups_Header_Field_Groups: 'Field Groups',
  PARAM_PinGroups_Confirm_Overwrite: 'Replace {0} in {1}?',
  PARAM_PinGroups_Confirm_Delete: 'Delete {0} in {1}?',
  PARAM_PinGroups_Loaded: 'Loaded {0}.',
  PARAM_PinGroups_Saved: 'Saved {0}.',
  PARAM_PinGroups_Deleted: 'Deleted {0}.',
})

const view = (review: number, name: string): PinPreview => ({
  review,
  name,
  sections: [{ param: 'EquipParamWeapon', pins: ['1000', '-2'] }],
  problem: null,
})

async function show(more: MockHandlers = {}) {
  let review = 0
  const settings = {}
  const names: Record<string, string[]> = { Params: ['Player'], Rows: ['Weapons'], Fields: ['Damage'] }
  const mock = mockBackend({
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'param/pin-groups/list': ({ kind }) => names[kind]!,
    'param/pin-groups/preview': ({ name }) => view(++review, name),
    'param/pin-groups/create': ({ name, kind }) => {
      if (names[kind]!.includes(name)) return ++review
      names[kind]!.push(name)
      return null
    },
    'param/pin-groups/confirm': () => null,
    'param/pin-groups/clear': () => null,
    ...more,
  })
  const page = await render(Panel)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const sent = (command: string) =>
    mock.calls.filter((call) => call.name === 'param/pin-groups/' + command).map((call) => call.args)
  const tab = (item: string) => page.getByRole('tab', { name: item + ' Groups' })
  const name = page.getByRole('textbox', { name: 'PARAM_PinGroups_Input_Name_Hint' })
  await expect.element(button('Player')).toBeVisible()
  return { page, button, sent, tab, name, mock, names }
}

test('switch kinds, preview rows, load only on command and double-click, and clear pins without deleting files', async () => {
  const { page, button, sent, tab, mock } = await show()
  await tab('Row').click()
  await button('Weapons').click()
  await expect.element(page.getByText('EquipParamWeapon')).toBeVisible()
  await expect.element(page.getByText('-2')).toBeVisible()
  expect(sent('confirm')).toEqual([])
  await button('PARAM_PinGroups_Action_Load').click()
  await expect.element(page.getByText('Loaded Weapons.')).toBeVisible()
  await tab('Field').click()
  await button('Damage').dblClick()
  await expect.element(page.getByText('Loaded Damage.')).toBeVisible()
  expect(sent('confirm')).toEqual([
    { action: 'Load', review: 1 },
    { action: 'Load', review: 3 },
  ])
  for (const item of ['Param', 'Row', 'Field']) {
    await button('PARAM_PinGroups_Action_Clear_' + item + '_Pins').click()
    const toggle = page.getByRole('checkbox', { name: 'PARAM_PinGroups_Checkbox_Pinned_' + item + 's_Only' })
    await toggle.click()
    await expect.element(toggle).toBeChecked()
  }
  expect(sent('clear')).toEqual([{ kind: 'Params' }, { kind: 'Rows' }, { kind: 'Fields' }])
  expect(mock.calls.filter((call) => call.name === 'settings/set').map((call) => call.args)).toEqual([
    { values: { Param_PinGroups_ShowOnlyPinnedParams: true } },
    { values: { Param_PinGroups_ShowOnlyPinnedRows: true } },
    { values: { Param_PinGroups_ShowOnlyPinnedFields: true } },
  ])
  expect(sent('confirm')).toHaveLength(2)
})

test('create uses the selected folder and the latest name, overwrite and delete require separate confirmation', async () => {
  const { page, button, sent, tab, name, mock, names } = await show()
  await tab('Row').click()
  await name.fill('Bosses')
  const save = button('PARAM_PinGroups_Action_Create_Row_Pin_Group')
  await save.click()
  await expect.element(page.getByText('Saved Bosses.')).toBeVisible()
  expect(sent('create')).toEqual([{ name: 'Bosses', kind: 'Rows' }])
  const dialog = screen.getByRole('dialog')
  await name.fill('Bosses')
  await userEvent.keyboard('{Tab}')
  await save.click()
  await expect.element(dialog.getByText('Replace Bosses in Row Groups?')).toBeVisible()
  const cancel = dialog.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' })
  await cancel.click()
  expect(sent('confirm')).toEqual([])
  await save.click()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Overwrite' }).click()
  await expect.element(page.getByText('Saved Bosses.')).toBeVisible()
  expect(sent('confirm')).toEqual([{ action: 'Overwrite', review: 3 }])

  const remove = button('PARAM_PinGroups_Action_Delete')
  await remove.click()
  await expect.element(dialog.getByText('Delete Bosses in Row Groups?')).toBeVisible()
  await cancel.click()
  expect(sent('confirm')).toHaveLength(1)
  mock.use({
    'param/pin-groups/confirm': () => {
      names.Rows = ['Weapons']
      return null
    },
  })
  await remove.click()
  await dialog.getByRole('button', { name: 'PARAM_PinGroups_Action_Delete' }).click()
  await expect.element(page.getByText('Deleted Bosses.')).toBeVisible()
  await expect.element(button('Bosses')).not.toBeInTheDocument()
  expect(sent('confirm').at(-1)).toEqual({ action: 'Delete', review: 4 })
})

test('late previews do not change another folder and broken contents cannot be loaded', async () => {
  let finish!: (value: PinPreview) => void
  const { page, button, sent, tab } = await show({
    'param/pin-groups/preview': ({ name }) =>
      name === 'Player'
        ? new Promise<PinPreview>((resolve) => (finish = resolve))
        : { ...view(2, name), problem: 'Malformed rows.' },
  })
  await button('Player').click()
  await vi.waitFor(() => expect(finish).toBeTruthy())
  await tab('Row').click()
  await button('Weapons').click()
  await expect.element(page.getByText('Malformed rows.')).toBeVisible()
  finish(view(1, 'Old selection'))
  await button('Weapons').dblClick()
  await expect.element(page.getByText('Malformed rows.')).toBeVisible()
  await expect.element(button('PARAM_PinGroups_Action_Load')).toHaveAttribute('aria-disabled', 'true')
  expect(sent('confirm')).toEqual([])
})

test('a changed file invalidates the selection and requires another preview', async () => {
  const { page, button, sent } = await show({
    'param/pin-groups/confirm': () => {
      throw new ApiError({ code: 'Conflict', message: 'Review again.', details: null })
    },
  })
  await button('Player').click()
  await button('PARAM_PinGroups_Action_Load').click()
  await expect.element(page.getByText('Review again.')).toBeVisible()
  await expect.element(button('PARAM_PinGroups_Action_Load')).not.toBeInTheDocument()
  await button('Player').click()
  await expect.element(button('PARAM_PinGroups_Action_Load')).toBeVisible()
  expect(sent('preview')).toHaveLength(2)
})
