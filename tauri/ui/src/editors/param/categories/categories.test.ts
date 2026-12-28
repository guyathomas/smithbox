import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ParamCategoryItem, ParamCategoryList } from '../../../bindings/ed-param/categories'
import Page from '../finders_compare/Page.test.svelte'
import Categories from './Categories.svelte'

setTexts({
  PARAM_Category_Name: 'Name ({0})',
  PARAM_Category_Use_Name: 'Use {0}',
  PARAM_Category_Confirm_Import: 'Import {0}, replacing {1}?',
  PARAM_Category_Confirm_Restore: 'Back up {0} files?',
  PARAM_Category_Confirm_Delete: 'Remove {0}?',
  PARAM_Find_Target_Remove: 'Remove {0}',
})

const item: ParamCategoryItem = {
  key: 'Chars',
  name: 'Characters',
  params: ['NpcParam'],
  position: 'Top',
  custom: true,
}
const panel: ParamCategoryList = {
  revision: 'read v1',
  items: [item],
  params: ['NpcParam', 'EquipParamWeapon'],
  legacy: [{ ...item, name: 'People' }],
  legacyProblem: null,
  projectFiles: 1,
  language: 'English',
  display: true,
  additions: true,
  overrides: false,
}
let project = 19900
async function open(more: MockHandlers = {}) {
  const mock = mockBackend({
    'param/categories/load': () => panel,
    'param/categories/change': () => ({ ...panel, revision: 'saved v2' }),
    ...more,
  })
  const view = await render(Page, { project: ++project, page: Categories })
  const button = (name: string) => view.getByRole('button', { name, exact: true })
  const sent = () => mock.calls.filter((call) => call.name === 'param/categories/change').map((call) => call.args)
  const dialog = view.getByRole('dialog').or(view.getByRole('alertdialog'))
  return { button, view, dialog, sent }
}

test('a category uses the current language, chosen params and list position', async () => {
  const { view, button, sent } = await open()
  await button('PARAM_ListCat_Action_Create_Entry').click()
  const name = view.getByRole('textbox', { name: 'Name (English)' })
  await name.fill('Weapons')
  await userEvent.keyboard('{Enter}')
  await view.getByRole('combobox', { name: /PARAM_Find_Target_Add/ }).click()
  await view.getByRole('option', { name: 'EquipParamWeapon' }).click()
  await view.getByText('PARAM_Category_Normal').click()
  await view.getByRole('option', { name: 'PARAM_ListCat_Checkbox_Force_Bottom' }).click()
  await button('PARAM_ListCat_Action_Save').click()
  await vi.waitFor(() =>
    expect(sent()).toEqual([
      {
        revision: 'read v1',
        action: { kind: 'Save', key: null, name: 'Weapons', params: ['EquipParamWeapon'], position: 'Bottom' },
      },
    ]),
  )
})

test('a category can include a param that is not loaded, only once', async () => {
  const { view, button, sent } = await open()
  await button('PARAM_ListCat_Action_Edit_Entry').click()
  for (let i = 0; i < 2; i++) {
    await view.getByRole('combobox', { name: /PARAM_Find_Target_Add/ }).click()
    await view.getByRole('combobox', { name: 'KIT_Search' }).fill('FutureParam')
    await view.getByRole('option', { name: 'Use FutureParam' }).click()
  }
  await button('PARAM_ListCat_Action_Save').click()
  await vi.waitFor(() => expect(sent()).toMatchObject([{ action: { params: ['NpcParam', 'FutureParam'] } }]))
})

test('a conflict keeps the typed name and the key the user actually opened', async () => {
  const { view, button, sent } = await open({
    'param/categories/change': () => {
      throw new ApiError({ code: 'Conflict', message: 'file changed', details: null })
    },
  })
  await button('PARAM_ListCat_Action_Edit_Entry').click()
  await button('Remove NpcParam').click()
  const name = view.getByRole('textbox', { name: 'Name (English)' })
  await name.fill('Actors')
  await button('PARAM_ListCat_Action_Save').click()
  await expect.element(view.getByText('file changed')).toBeVisible()
  await expect.element(name).toHaveValue('Actors')
  expect(sent()).toEqual([
    {
      revision: 'read v1',
      action: { kind: 'Save', key: 'Chars', name: 'Actors', params: [], position: 'Top' },
    },
  ])
  await button('INTERFACE_Message_Box_Cancel').click()
  await expect.element(button('PARAM_ListCat_Action_Edit_Entry')).toBeVisible()
})

test('preview, import, delete and restore are confirmed against the current revision', async () => {
  const { view, dialog, button, sent } = await open()
  await expect.element(view.getByText('People')).toBeVisible()
  await button('PARAM_Category_Import').click()
  await expect.element(dialog.getByText('Import 1, replacing 1?')).toBeVisible()
  expect(sent()).toHaveLength(0)
  await dialog.getByRole('button', { name: 'PARAM_Category_Import' }).click()
  await button('PARAM_ListCat_Action_Delete_Entry').click()
  await expect.element(dialog.getByText('Remove Characters?')).toBeVisible()
  await dialog.getByRole('button', { name: 'PARAM_ListCat_Action_Delete_Entry' }).click()
  await button('PARAM_ListCat_Action_Restore').click()
  await expect.element(dialog.getByText('Back up 1 files?')).toBeVisible()
  await dialog.getByRole('button', { name: 'PARAM_ListCat_Action_Restore' }).click()
  await vi.waitFor(() =>
    expect(sent()).toEqual([
      { revision: 'read v1', action: { kind: 'Import' } },
      { revision: 'saved v2', action: { kind: 'Delete', key: 'Chars' } },
      { revision: 'saved v2', action: { kind: 'Restore' } },
    ]),
  )
})

test('disabling additions keeps the restore control for project copies', async () => {
  const { button } = await open({ 'param/categories/load': () => ({ ...panel, additions: false }) })
  await expect.element(button('PARAM_ListCat_Action_Edit_Entry')).toBeDisabled()
  await expect.element(button('PARAM_Category_Import')).toBeDisabled()
  await expect.element(button('PARAM_ListCat_Action_Restore')).toBeEnabled()
})
