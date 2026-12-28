import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps } from '$lib/props/testing'
import type { FaceFileInfo, FaceIssues, FaceRow } from '../../bindings/ed-facegen/facegen_core'
import type { FacePanel } from '../../bindings/ed-facegen/ui'
import Panel from './Panel.test.svelte'
import Check from './ui/Check.svelte'
import FaceList from './ui/FaceList.svelte'
import Library from './ui/Library.svelte'
import Properties from './ui/Properties.svelte'
import Randomise from './ui/Randomise.svelte'
import References from './ui/References.svelte'
import { byteOf, readValue, valueOf, valueText } from './ui/slider'
import './ui/panels'

setTexts({
  FACEGEN_Assign_Apply: 'Apply to {0} Rows',
  FACEGEN_Assign_Tick_Shown: 'Tick Shown ({0})',
  FACEGEN_Assign_Title: 'Assign Face {0}',
  FACEGEN_Assign_Wears: 'face {0}',
  FACEGEN_Check_Create_Face: 'Create Face {0} as a Copy of {1}',
  FACEGEN_Check_Missing: 'Missing ({0})',
  FACEGEN_Check_Hidden_Slider: 'Hidden ({0})',
  FACEGEN_Check_Unused: '{0} of {1} not worn',
  FACEGEN_Group_Paste: "Paste Group '{0}'",
  FACEGEN_Group_Paste_Selected: "Paste Group '{0}' onto {1}",
  FACEGEN_Library_Import_Header: "Import '{0}'",
  FACEGEN_Library_Other_Game: 'Made in {0}',
  FACEGEN_Library_Saved: 'Saved to {0}',
  FACEGEN_List_Count: '{0} of {1} faces',
  FACEGEN_List_User_Count: 'x{0}',
  FACEGEN_Randomise_Make_Variations: 'Make {0} Variations',
  FACEGEN_Randomise_Selected: 'Randomise {0} Selected Faces',
  FACEGEN_References_Missing: 'Missing ({0})',
  FACEGEN_References_Dress: 'Preview in This Outfit',
  FACEGEN_References_Dressed: '(previewed)',
  FACEGEN_References_Undress: 'Preview Bare',
  FACEGEN_References_Other_Param: 'Only for {0}',
  FACEGEN_References_Users: 'Characters ({0})',
  FACEGEN_Slider_Not_A_Number: '{0} is no number',
  FACEGEN_Slider_Value: '{0}, value',
  FACEGEN_Value_Reset_Neutral: 'Reset to Neutral ({0})',
})

const person = (row: number, id: number): FaceRow => ({ doc: 8, param: 'CharaInitParam', row, id, label: `${id} Npc` })
const shown: FacePanel = {
  param: 7,
  paramName: 'FaceParam',
  isReferenced: true,
  storesModes: false,
  total: 3,
  face: { row: 2, id: 200, name: 'Second', label: '200 Second', isNew: false },
  selected: [2, 3],
  search: '',
  exact: false,
  copied: { title: 'Skin', param: 'FaceParam' },
  version: 1,
  docs: [7],
}

let project = 970
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}, panel: Partial<FacePanel> = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({
    'facegen/faces': [
      { id: 1, cells: ['100', 'First', '4'], vanilla: 'Modified' },
      { id: 2, cells: ['200', 'Second', ''] },
      { id: 3, cells: ['300', 'Third', ''] },
    ],
    'facegen/characters': [
      { id: 11, cells: ['10', 'Npc 1', '5000'] },
      { id: 12, cells: ['20', 'Npc 2', '100'] },
    ],
  })
  lists.selected.add(2).add(3)
  lists.active = 2
  const mock = mockBackend({
    ...lists.handlers,
    'facegen/panel': () => ({ ...shown, ...panel }),
    'facegen/params': () => ({
      faces: [
        { doc: 7, name: 'FaceParam' },
        { doc: 9, name: 'FaceGenParam' },
      ],
      characters: [{ doc: 8, name: 'CharaInitParam' }],
      field: 'npcPlayerFaceGenId',
      version: 1,
    }),
    'facegen/layout': () => ({
      groups: ['Skin', 'Eyes'].map((title) => ({ title, fields: [] })),
      version: 1,
      docs: [7],
    }),
    'settings/get': () => ({ FaceGenEditor_Show_Internal_Names: false }),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, lists, sent, id }
}
const nothing = () => null

test('a slider shows the value of the game', () => {
  const range = [-3, 3] as const
  expect([byteOf(range, -9), byteOf(range, 0), byteOf(range, 3)]).toEqual([0, 128, 255])
  expect(valueText(range, valueOf(range, 0))).toBe('-3.00')
  expect(valueText([0, 100], 50)).toBe('50.0')
  expect(valueText([0, 1], 0.5)).toBe('0.500')
  // The value that is shown for a byte gives the same byte again, also when the first is the greater one
  for (const range of [
    [-3, 3],
    [0, 1],
    [2, -2],
    [0, 255],
  ] as const)
    for (let byte = 0; byte < 256; byte++) expect(readValue(valueText(range, valueOf(range, byte)), range)).toBe(byte)
  expect([readValue('12.6', null), readValue('900', null), readValue(' ', null)]).toEqual([13, 255, undefined])
  expect(readValue('x', range)).toBeUndefined()
})

test('the list shows who wears a face and does things with the selected ones', async () => {
  const { sent, mock } = await setup(FaceList, {
    'facegen/param': nothing,
    'facegen/rows/new': nothing,
    'facegen/rows/duplicate': nothing,
    'facegen/rows/delete': nothing,
    'facegen/rows/text': () => '200\n300\n',
    'param/row/copy': () => null,
    'param/row/reset': nothing,
    'param/row/rename': nothing,
    'project/navigate': nothing,
    'platform/write-clipboard': nothing,
  })
  const options = screen.getByRole('option')
  await expect.element(options.filter({ hasText: 'First' })).toHaveTextContent('100 First x4')
  await expect.element(screen.getByText('3 of 3 faces')).toBeVisible()

  await screen.getByRole('button', { name: 'FACEGEN_List_New_Face' }).click()
  await screen.getByRole('button', { name: 'FACEGEN_List_Duplicate' }).click()
  await screen.getByRole('button', { name: 'FACEGEN_List_Delete' }).click()
  const args = { param: 7, text: '', exact: false, usage: 'All' }
  await expect.poll(() => sent('facegen/rows/delete')).toEqual([args])
  expect(sent('facegen/rows/new').length + sent('facegen/rows/duplicate').length).toBe(2)

  // Only the unused ones, which the count says
  await screen.getByRole('button', { name: 'FACEGEN_List_Usage' }).click()
  await screen.getByRole('menuitemcheckbox', { name: 'FACEGEN_List_Usage_Unused' }).click()
  await expect.element(screen.getByRole('status')).toHaveTextContent('3 of 3 faces - FACEGEN_List_Usage_Unused')
  expect(mock.calls.findLast(({ name }) => name === 'list/refresh' || name === 'list/open')?.args).toMatchObject({
    args: { ...args, usage: 'Unused' },
  })

  // The menu of a row
  const second = options.filter({ hasText: 'Second' })
  await second.click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'PARAM_RowWindow_Context_Action_Revert_to_Default' }).click()
  await expect.poll(() => sent('param/row/reset')).toEqual([{ view: 0, rows: [2, 3] }])
  await second.click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'PARAM_RowWindow_Edit_Row', exact: true }).click()
  const name = screen.getByRole('dialog').getByRole('textbox').nth(1)
  await name.fill('Other')
  await screen
    .getByRole('dialog')
    .getByRole('button', { name: /Apply|OK/ })
    .first()
    .click()
  await expect.poll(() => sent('param/row/rename')).toEqual([{ view: 0, rows: [2, 3], name: 'Other' }])
  await screen.getByRole('button', { name: 'FACEGEN_Open_In_Param_Editor' }).click()
  await expect.poll(() => sent('project/navigate')).toEqual(['param/select/-1/FaceParam/200'])
})

test('a face is given to the ticked characters', async () => {
  const { sent } = await setup(FaceList, {
    'facegen/assign': nothing,
    'facegen/characters/shown': () => [11, 12],
  })
  await screen.getByRole('button', { name: 'FACEGEN_Assign_Menu' }).click()
  const dialog = screen.getByRole('dialog', { name: 'Assign Face 200' })
  await expect.element(dialog.getByText('face 5000')).toBeVisible()
  const apply = (count: number) => dialog.getByRole('button', { name: `Apply to ${count} Rows` })
  await expect.element(apply(0)).toBeDisabled()
  await dialog.getByRole('button', { name: 'Tick Shown (2)' }).click()
  await expect.element(apply(2)).toBeEnabled()
  await dialog.getByRole('checkbox', { name: /Npc 2/ }).click()
  await apply(1).click()
  await expect.poll(() => sent('facegen/assign')).toEqual([{ face: 200, rows: [11] }])
  await expect.element(dialog).not.toBeInTheDocument()
})

test('the fields are edited as values of the game', async () => {
  const slider = { kind: 'Custom' as const, name: 'facegen/slider' }
  const fields = fakeProps({
    2: [
      { path: 'group/0', label: 'Skin', widget: { kind: 'Group' } },
      {
        path: 'age',
        label: 'Age',
        depth: 1,
        widget: { ...slider, data: { range: [-3, 3], neutral: 128 } },
        value: ['0'],
      },
      {
        path: 'mode',
        label: 'Mode',
        depth: 1,
        widget: { ...slider, data: { range: null, neutral: 128 } },
        value: ['9'],
      },
    ],
  })
  const { sent } = await setup(Properties, {
    ...fields.handlers,
    'facegen/group/paste': nothing,
    'facegen/randomise': nothing,
    'param/row/rename': nothing,
    'project/navigate': nothing,
  })
  const value = screen.getByRole('textbox', { name: 'Age, value' })
  await expect.element(value).toHaveValue('-3.00')
  await value.fill('3')
  await value.click()
  await screen.getByRole('textbox', { name: 'Mode, value' }).click()
  const set = (path: string, text: string) => ({ kind: 'Set', path, text: [text] })
  await expect
    .poll(() => fields.sent.at(-1))
    .toMatchObject({
      edit: set('age', '255'),
      objects: [2],
      history: { editor: 'param', view: 0 },
    })
  await value.fill('x')
  await screen.getByRole('textbox', { name: 'Mode, value' }).click()
  await expect.element(screen.getByText('x is no number')).toBeVisible()

  // A drag: values on the way, one edit at the end
  const track = screen.getByRole('slider', { name: 'Mode' }).element() as HTMLInputElement
  const before = fields.sent.length
  for (const at of ['40', '70']) {
    track.value = at
    track.dispatchEvent(new Event('input', { bubbles: true }))
  }
  track.dispatchEvent(new Event('change', { bubbles: true }))
  await expect.poll(() => fields.sent.at(-1)?.edit).toEqual(set('mode', '70'))
  const on = fields.sent.slice(before).filter(({ command }) => command.includes('edit'))
  expect(on).toHaveLength(1)

  await screen.getByText('Mode', { exact: true }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'Reset to Neutral (128)' }).click()
  await expect.poll(() => fields.sent.at(-1)?.edit).toEqual(set('mode', '128'))
  await screen.getByText('Skin', { exact: true }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: "Paste Group 'Skin' onto 2" }).click()
  await expect.poll(() => sent('facegen/group/paste')).toEqual([{ rows: [2, 3] }])

  await screen.getByRole('textbox', { name: 'FACEGEN_Properties_Name_Hint' }).fill('New name')
  await value.click()
  await expect.poll(() => sent('param/row/rename')).toEqual([{ view: 0, rows: [2], name: 'New name' }])
  await screen.getByRole('button', { name: 'Randomise 2 Selected Faces' }).click()
  await expect.poll(() => sent('facegen/randomise')).toMatchObject([{ rows: [2, 3], options: { strength: 0.5 } }])
})

test('the references lead to the characters', async () => {
  let dressed: number | null = null
  const { sent, mock, id } = await setup(References, {
    'facegen/references': () => ({
      other: null,
      users: [person(12, 20)],
      missing: [{ row: person(11, 10), face: 5000 }],
      dressed,
      version: 1,
      docs: [7, 8],
    }),
    'facegen/references/dress': (row) => {
      dressed = row === 12 ? 20 : null
      return null
    },
    'project/navigate': nothing,
  })
  const user = screen.getByRole('button', { name: 'CharaInitParam: 20 Npc' })
  await user.click()
  await expect.poll(() => sent('project/navigate')).toEqual(['param/select/-1/CharaInitParam/20'])
  const dress = screen.getByRole('menuitem', { name: 'Preview in This Outfit' })
  const bare = screen.getByRole('menuitem', { name: 'Preview Bare' })
  await user.click({ button: 'right' })
  await expect.element(bare).toHaveAttribute('aria-disabled', 'true')
  await dress.click()
  await expect.poll(() => sent('facegen/references/dress')).toEqual([12])
  const refresh = () => mock.emit({ kind: 'view-changed', editor: 'facegen', project: id, view: 0, change: 'Filter' })
  refresh()
  await expect.element(user).toHaveAttribute('aria-current', 'true')
  await expect.element(screen.getByText('(previewed)')).toBeVisible()
  await screen.getByRole('button', { name: 'KIT_Toggle_Section' }).click()
  const missing = screen.getByRole('button', { name: 'CharaInitParam: 10 Npc → 5000' })
  await missing.click({ button: 'right' })
  await expect.element(dress).toHaveAttribute('aria-disabled', 'true')
  await bare.click()
  await expect.poll(() => sent('facegen/references/dress')).toEqual([12, null])
  refresh()
  await expect.element(screen.getByText('(previewed)')).not.toBeInTheDocument()
  expect(sent('project/navigate')).toHaveLength(1)
})

test('random values leave the locked groups, and each use has another seed', async () => {
  const { sent } = await setup(Randomise, { 'facegen/randomise': nothing, 'facegen/variations': () => [4, 5] })
  await screen.getByRole('checkbox', { name: 'Eyes' }).click()
  await screen.getByRole('radio', { name: 'FACEGEN_Randomise_From_Neutral' }).click()
  await screen.getByRole('button', { name: 'Randomise 2 Selected Faces' }).click()
  await expect.poll(() => sent('facegen/randomise')).toHaveLength(1)
  await screen.getByRole('button', { name: 'Make 5 Variations' }).click()
  await expect.poll(() => sent('facegen/variations')).toHaveLength(1)
  const options = { strength: 0.5, aroundCurrent: false, parts: true, colors: true, lockedGroups: ['Eyes'] }
  expect(sent('facegen/randomise')[0]).toMatchObject({ rows: [2, 3], options })
  expect(sent('facegen/variations')[0]).toMatchObject({ row: 2, count: 5, options })
})

test('the problems are looked for when asked, and a missing face is made', async () => {
  let found: FaceIssues = {
    issues: [
      { kind: 'MissingFace', row: person(11, 10), detail: '5000', face: 5000 },
      {
        kind: 'HiddenSlider',
        row: { doc: 7, param: 'FaceParam', row: 1, id: 100, label: '100 First' },
        detail: 'Slider 4',
        face: null,
      },
    ],
    faces: 3,
    unused: 2,
    version: 1,
    docs: [7, 8],
  }
  const { mock, sent, id } = await setup(Check, { 'facegen/check': () => found, 'facegen/create': () => 4 })
  await expect.element(screen.getByRole('button', { name: 'FACEGEN_Check_Run' })).toBeVisible()
  expect(sent('facegen/check')).toHaveLength(0)
  await screen.getByRole('button', { name: 'FACEGEN_Check_Run' }).click()
  await screen.getByRole('button', { name: 'Create Face 5000 as a Copy of 200 Second' }).click()
  await expect.poll(() => sent('facegen/create')).toEqual([{ source: 2, character: 11 }])
  await expect.element(screen.getByText('2 of 3 not worn')).toBeVisible()
  found = { ...found, issues: [], unused: 0 }
  const cause = { kind: 'Edit', history: { editor: 'param', view: 0 } } as const
  mock.emit({ kind: 'doc-changed', project: id, cause, version: 2, docs: [8], ids: 'All' })
  await expect.element(screen.getByText('FACEGEN_Check_Clean')).toBeVisible()
})

test('a face goes into a file and comes from one', async () => {
  const file = (name: string, isSameGame: boolean): FaceFileInfo => ({
    path: `/faces/${name}.json`,
    name,
    source: { game: isSameGame ? 'ER' : 'DS3', isSameGame, param: 'FaceParam', id: 5, saved: '2026-01-02T03:04:05Z' },
    error: null,
  })
  const { sent } = await setup(Library, {
    'facegen/library': () => ({
      folder: '/faces',
      files: [
        file('Mine', true),
        file('Theirs', false),
        { path: '/faces/bad.json', name: 'bad', source: null, error: 'It is damaged.' },
      ],
    }),
    'facegen/save': () => '/faces/Second.json',
    'facegen/import': () => ({ row: 2, notes: ['12 fields copied.'] }),
  })
  await screen.getByRole('button', { name: 'FACEGEN_Library_Save', exact: true }).click()
  await expect.element(screen.getByText('Saved to /faces/Second.json')).toBeVisible()
  expect(sent('facegen/save')).toEqual([{ row: 2, name: 'Second', to: { kind: 'Library', library: 'Shared' } }])

  await expect.element(screen.getByRole('button', { name: /^bad/ })).toBeDisabled()
  await screen.getByRole('button', { name: /^Theirs/ }).click()
  await expect.element(screen.getByText('Made in DS3')).toBeVisible()
  await expect.element(screen.getByRole('checkbox', { name: 'FACEGEN_Import_Parts' })).toBeDisabled()
  await screen.getByRole('checkbox', { name: 'FACEGEN_Import_Colours' }).click()
  await screen.getByRole('button', { name: 'FACEGEN_Import_New' }).click()
  await expect.element(screen.getByText('12 fields copied.')).toBeVisible()
  const options = { shape: true, colors: false, parts: true, other: false }
  expect(sent('facegen/import')).toEqual([{ path: '/faces/Theirs.json', row: 2, options, asNew: true }])
})
