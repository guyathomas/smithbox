import { expect, test, vi } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { saveAll, shell } from '$lib/shell'
import './panels'
import { log } from '$lib/shell/log.svelte'
import type { CheckedModels, ComparedModel } from '../../../bindings/ed-model/check_diff'
import type { ModelViewState } from '../../../bindings/ed-model/model_edits'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import History from './History.svelte'
import { checkBeforeSave, checkNow, found, saveAnyway } from './save-check.svelte'
import SaveCheck from './SaveCheck.svelte'
import VanillaCompare from './VanillaCompare.svelte'

setTexts({
  MODEL_Vanilla_Tool_Added: '{0} is new',
  MODEL_Vanilla_Tool_Unchanged: '{0} is the same',
  MODEL_Vanilla_Tool_Fields: '{0}: {1} fields differ',
  MODEL_Vanilla_Tab_Modified: 'Modified ({0})',
  MODEL_Vanilla_Tab_Added: 'Added ({0})',
  MODEL_Vanilla_Tab_Removed: 'Removed ({0})',
  MODEL_Vanilla_Kind_Node: 'Bone',
  MODEL_Vanilla_Kind_Material: 'Material',
  MODEL_Vanilla_Kind_Mesh: 'Mesh',
  MODEL_Vanilla_Tool_No_Vanilla: 'No vanilla {0}',
  MODEL_Vanilla_Reading: 'Reading {0}',
  MODEL_History_Tool_Steps_Header: 'Steps ({0} of {1})',
  MODEL_History_Tool_Kept_Header: 'Kept ({0} of {1})',
  MODEL_History_Tool_Kept_Steps: '{0} steps',
  MODEL_SaveCheck_Summary: '{0} errors, {1} warnings, {2} notes in {3} models',
  MODEL_SaveCheck_Log_Stopped: 'Not saved: {0} errors, {1} warnings',
})

const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }
let project = 1300
async function setup(of: Component<Record<string, never>>, handlers: MockHandlers) {
  await screen.viewport(900, 750)
  const id = ++project
  const mock = mockBackend({ 'settings/set': () => null, ...handlers })
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { page, sent, mock, id, api: projectApi(id) }
}

const compared: ComparedModel = {
  name: 'c1000',
  hasVanilla: true,
  counts: [{ kind: 'node', current: 6, vanilla: 7, modified: 2, added: 3, removed: 4 }],
  modified: [{ object: 20, kind: 'node', name: 'Hand', selected: true }],
  added: [{ object: 30, kind: 'material', name: 'Silk', selected: false }],
  removed: [
    { kind: 'node', index: 6, name: 'Unused' },
    { kind: 'mesh', index: 1, name: 'Mesh 1' },
  ],
  selected: {
    object: 20,
    kind: 'node',
    name: 'Hand',
    added: false,
    fields: [
      { path: 'Translation', current: '4, 0, 0', vanilla: '1, 0, 0', isGeometry: false, canRevert: true },
      { path: 'Skeletons', current: '3', vanilla: '2', isGeometry: false, canRevert: false },
    ],
  },
  docs: [9],
}

test('a model beside that of the game', async () => {
  const { page, sent } = await setup(VanillaCompare, {
    'model/vanilla/compare': () => compared,
    'model/vanilla/revert': () => changes,
    'model/vanilla/restore': () => changes,
    'model/view/select': () => null,
    'model/view/revert': () => null,
  })
  await expect.element(page.getByText('Bone: Hand: 2 fields differ')).toBeVisible()
  const counts = page.getByRole('table', { name: 'MODEL_Vanilla_Tool_Summary_Header' })
  await expect.element(counts.getByRole('row').nth(1)).toHaveTextContent('MODEL_Vanilla_Kind_Nodes67234')

  // What can't be set back alone has no button
  const revert = page.getByRole('button', { name: 'MODEL_Vanilla_Tool_Revert', exact: true })
  expect(revert.elements()).toHaveLength(1)
  await revert.click()
  await page.getByRole('button', { name: 'MODEL_Vanilla_Tool_Revert_Object' }).click()
  await vi.waitFor(() =>
    expect(sent('model/vanilla/revert')).toEqual([
      { view: 0, object: 20, path: 'Translation' },
      { view: 0, object: 20, path: null },
    ]),
  )

  await page.getByRole('tab', { name: 'Added (1)' }).click()
  await page.getByRole('button', { name: 'Material: Silk' }).click()
  await vi.waitFor(() => expect(sent('model/view/select')).toEqual([{ view: 0, objects: [30], mode: 'Replace' }]))
  // The contents are asked to show it
  await vi.waitFor(() => expect(sharedOf(project).wanted[0]).toBe(true))

  await page.getByRole('tab', { name: 'Removed (2)' }).click()
  await expect.element(page.getByText('Mesh: Mesh 1')).toBeVisible()
  const restore = page.getByRole('button', { name: 'MODEL_Vanilla_Tool_Restore' })
  expect(restore.elements()).toHaveLength(1)
  await restore.click()
  await vi.waitFor(() => expect(sent('model/vanilla/restore')).toEqual([{ view: 0, kind: 'node', index: 6 }]))

  // The whole model only after a question
  await page.getByRole('button', { name: 'MODEL_Vanilla_Tool_Revert_Model' }).click()
  expect(sent('model/view/revert')).toEqual([])
  await screen.getByRole('button', { name: 'MODEL_Vanilla_Revert_Model_Yes' }).click()
  await vi.waitFor(() => expect(sent('model/view/revert')).toEqual([{ view: 0 }]))
})

test("the game's model is read once, and again after it was dropped", async () => {
  const empty = { ...compared, counts: [], modified: [], added: [], removed: [], selected: null }
  let now: ComparedModel = { ...empty, hasVanilla: null }
  let end = () => {}
  const { page, sent, mock, id } = await setup(VanillaCompare, {
    'model/vanilla/compare': () => now,
    'model/vanilla/read': () => new Promise<boolean>((resolve) => (end = () => resolve(false))),
  })
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'model', view: 0, change: 'Filter' })
  await expect.element(page.getByText('Reading c1000')).toBeVisible()
  changed()
  await vi.waitFor(() => expect(sent('model/vanilla/compare')).toHaveLength(2))
  expect(sent('model/vanilla/read')).toEqual([{ view: 0 }])
  now = { ...empty, hasVanilla: false }
  end()
  changed()
  await expect.element(page.getByText('No vanilla c1000')).toBeVisible()
  now = { ...empty, hasVanilla: null }
  changed()
  await vi.waitFor(() => expect(sent('model/vanilla/read')).toHaveLength(2))
})

const state: ModelViewState = {
  view: 0,
  model: { model: 9, file: 1, name: 'c1000', unsaved: true },
  loading: null,
  selection: [],
  selectedName: null,
  rootSelected: false,
  canPull: false,
  parked: [{ steps: 4, model: 8, file: 2, name: 'c1010', unsaved: true }],
  version: 1,
  docs: [9],
}

test('the steps of a model and the models that keep theirs', async () => {
  const step = (id: number, name: string) => ({ id, name, details: null })
  const { page, sent } = await setup(History, {
    'edit/steps': () => ({
      version: 1,
      refused: null,
      undo: [step(3, 'Delete Hand'), step(2, 'Move Hand'), step(1, 'Add Hand')],
      redo: [step(4, 'Rename Hand')],
    }),
    'edit/undo-to': () => changes,
    'edit/redo-to': () => changes,
    'edit/undo': () => changes,
    'model/view/state': () => state,
    'model/view/choose': () => null,
    'model/forget': () => null,
    'settings/get': () => ({ ModelEditor_History_Parked_Limit: 5 }),
  })
  await expect.element(page.getByRole('heading', { name: 'Steps (3 of 4)' })).toBeVisible()
  await expect.element(page.getByRole('button', { name: '3. Delete Hand' })).toHaveAttribute('aria-current', 'step')
  await page.getByRole('button', { name: '2. Move Hand' }).click()
  await page.getByRole('button', { name: '4. Rename Hand' }).click()
  await page.getByRole('button', { name: 'MODEL_History_Tool_Undo' }).click()
  const history = { editor: 'model', view: 0 }
  await vi.waitFor(() => expect(sent('edit/undo')).toEqual([history]))
  expect(sent('edit/undo-to')).toEqual([{ ...history, step: 2 }])
  expect(sent('edit/redo-to')).toEqual([{ ...history, step: 4 }])

  await expect.element(page.getByRole('heading', { name: 'Kept (1 of 5)' })).toBeVisible()
  const kept = page.getByRole('group', { name: 'c1010' })
  await expect.element(kept.getByText('c1010* 4 steps')).toBeVisible()
  await kept.getByRole('button', { name: 'MODEL_History_Tool_Kept_Load' }).click()
  const load = { kind: 'named', name: 'c1010', orFirst: false }
  await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([{ view: 0, file: 2, load }]))
  await kept.getByRole('button', { name: 'MODEL_History_Tool_Kept_Forget' }).click()
  await vi.waitFor(() => expect(sent('model/forget')).toEqual([{ model: 8 }]))
})

const problem = (severity: 'Error' | 'Warning' | 'Info', object: number | null, objectName: string) => ({
  severity,
  model: 9,
  modelName: 'c1000',
  object,
  objectName,
  text: `What is wrong with ${objectName}`,
})
const bad: CheckedModels = {
  models: [9],
  problems: [problem('Error', 20, 'Mesh 1'), problem('Warning', 21, 'Node 2'), problem('Info', 22, 'Dummy 3')],
  stopsSave: true,
}

test('a closed or empty save check never requests model locations', async () => {
  const { page, sent, api, id, mock } = await setup(SaveCheck, {
    'settings/get': () => ({ ModelEditor_SaveCheck_Enabled: true }),
    'model/check': () => ({ models: [9], problems: [], stopsSave: false }),
  })
  expect(sent('model/check/places')).toEqual([])
  await checkNow(api, 9)
  const dialog = page.getByRole('dialog', { name: 'MODEL_SaveCheck_Window_Title' })
  await expect.element(dialog.getByRole('status')).toHaveTextContent('MODEL_SaveCheck_Summary_None')
  mock.emit({ kind: 'view-changed', project: id, editor: 'model', view: 0, change: 'Filter' })
  await dialog.getByRole('button', { name: 'MODEL_SaveCheck_Close' }).click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('model/check/places')).toEqual([])
})

test('a save that is stopped', async () => {
  let checked = bad
  let isOn = true
  const { page, sent, api, id } = await setup(SaveCheck, {
    'settings/get': () => ({ ModelEditor_SaveCheck_Enabled: isOn, ModelEditor_SaveCheck_Stop_On_Warnings: false }),
    'model/check': () => checked,
    'model/check/places': (places) => ({ views: places.map(({ object }) => (object === 20 ? 1 : null)), docs: [9] }),
    'model/view/select': () => null,
    'model/save': () => ({ saved: ['chr/c1000.chrbnd.dcx'], failed: [], warnings: [] }),
  })
  const dialog = page.getByRole('dialog', { name: 'MODEL_SaveCheck_Window_Title' })
  isOn = false
  expect(await checkBeforeSave(api, 0, false)).toBe(true)
  isOn = true
  expect(await checkBeforeSave(api, null, true)).toBe(true)
  expect(sent('model/check')).toEqual([])
  await expect.element(dialog).not.toBeInTheDocument()

  expect(await checkBeforeSave(api, 0, false)).toBe(false)
  expect(sent('model/check')).toEqual([{ view: 0, models: null }])
  await expect.element(dialog.getByRole('status')).toHaveTextContent('1 errors, 1 warnings, 1 notes in 1 models')
  expect(log.warnings.some(({ text }) => text === 'Not saved: 1 errors, 1 warnings')).toBe(true)
  // Notes only when they are asked for
  await expect.element(dialog.getByText('What is wrong with Node 2')).toBeVisible()
  await expect.element(dialog.getByText('What is wrong with Dummy 3')).not.toBeInTheDocument()
  await dialog.getByRole('checkbox', { name: 'MODEL_SaveCheck_Show_Info' }).click()
  await expect.element(dialog.getByText('What is wrong with Dummy 3')).toBeVisible()

  await expect.element(dialog.getByRole('button', { name: 'Mesh 1' })).toHaveAttribute('aria-disabled', 'false')
  await expect.element(dialog.getByRole('button', { name: 'Node 2' })).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('button', { name: 'Mesh 1' }).click()
  await vi.waitFor(() => expect(sent('model/view/select')).toEqual([{ view: 1, objects: [20], mode: 'Replace' }]))

  // Only what doesn't stop a save is left
  checked = { ...bad, problems: bad.problems.slice(1), stopsSave: false }
  await expect.element(dialog.getByRole('button', { name: 'MODEL_SaveCheck_Save_Anyway' })).toBeVisible()
  await dialog.getByRole('button', { name: 'MODEL_SaveCheck_Check_Again' }).click()
  await vi.waitFor(() => expect(sent('model/check').at(-1)).toEqual({ view: null, models: [9] }))
  await expect.element(dialog.getByText('MODEL_SaveCheck_Summary_Can_Save')).toBeVisible()
  await dialog.getByRole('button', { name: 'MODEL_SaveCheck_Save', exact: true }).click()
  await vi.waitFor(() => expect(sent('model/save')).toEqual([{ model: 9 }]))
  await expect.element(dialog).not.toBeInTheDocument()

  // The next save finds nothing that stops it, which closes a window that is open
  await checkNow(api, 9)
  await expect.element(dialog.getByRole('button', { name: 'MODEL_SaveCheck_Close' })).toBeVisible()
  await expect.element(dialog.getByRole('button', { name: /MODEL_SaveCheck_Save/ })).not.toBeInTheDocument()
  expect(await checkBeforeSave(api, 0, false)).toBe(true)
  expect(found.has(id)).toBe(false)
})

test('a save of everything that is stopped goes on without this check', async () => {
  const { sent, api, id } = await setup(SaveCheck, {
    'settings/get': () => ({ ModelEditor_SaveCheck_Enabled: true }),
    'model/check': () => bad,
    'model/check/places': (places) => ({ views: places.map(() => null), docs: [9] }),
    'files/unsaved': () => ({ saving: false, files: [{ editor: 'model', name: 'c1000', doc: 9 }] }),
    'files/save-all': () => ({ saved: [], failed: [], warnings: [] }),
  })
  shell.selected = id
  await saveAll()
  expect(found.get(id)?.save).toBe('all')
  expect(sent('files/save-all')).toEqual([])
  await saveAnyway(api, found.get(id)!)
  expect(sent('files/save-all')).toHaveLength(1)
  expect(sent('model/check')).toHaveLength(1)
  // The next one is checked again
  await saveAll()
  expect(sent('files/save-all')).toHaveLength(1)
  shell.selected = null
})
