import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ModelViewState } from '../../bindings/ed-model/model_edits'
import type { ViewedFile } from '../../bindings/ed-model/ui_lists'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Panel from './Panel.test.svelte'
import Contents from './ui/Contents.svelte'
import Files from './ui/Files.svelte'
import Models from './ui/Models.svelte'
import './ui/panels'

setTexts({
  MODEL_Contents_Drop_Dummy_Attach: 'Attach to {0}',
  MODEL_Contents_Drop_Dummy_Parent: 'Move to {0}',
  MODEL_Contents_Visibility: 'Show or hide {0}',
  MODEL_List_Options: '{0}: options',
  MODEL_List_Search: '{0}: search',
  MODEL_SourceList_Indexing_Edge: 'EDGE {0} of {1}',
})

const viewed: ViewedFile = {
  file: { id: 1, name: 'c1000', path: '/chr/c1000.chrbnd.dcx', list: 'characters' },
  models: ['c1000', 'c1000_1'],
  error: null,
  asked: null,
  hasAssets: true,
}
const shown = { model: 9, file: 1, name: 'c1000', unsaved: true }
const state: ModelViewState = {
  view: 0,
  model: shown,
  loading: null,
  selection: [],
  selectedName: null,
  parked: [],
  version: 1,
  docs: [9],
}
const info = { name: 'c1000', path: '/chr/c1000.chrbnd.dcx', hasCollision: false, hasChanges: true }
const UNDER_BONE = 2 ** 31
const nothing = () => null
const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }

let project = 1200
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'model/files': [
      { id: 1, cells: ['c1000', 'Ape', '1', '/chr/c1000.chrbnd.dcx', 'Ape'], selected: true, active: true },
      { id: 2, cells: ['c1010', '', '', '/chr/c1010.chrbnd.dcx', 'Hidden name'] },
    ],
    'model/file-models': [
      { id: 0, cells: ['c1000', '1', '', '[2 steps]'], selected: true, active: true },
      { id: 1, cells: ['c1000_1', '', '[View 1]', ''] },
    ],
    'model/contents': [
      { id: 9, cells: ['c1000', 'model', '', '1'], open: true },
      { id: UNDER_BONE + 90, cells: ['Node (2)', 'Node', '', ''], heading: true, depth: 1, open: true },
      { id: 20, cells: ['Master', 'Node', '', ''], depth: 2, open: true },
      { id: 21, cells: ['Hand', 'Node', '1', ''], depth: 3 },
      { id: UNDER_BONE + 30, cells: ['Master [100]', 'Dummy', '', ''], depth: 3 },
    ],
  })
  // The one that is shown
  lists.selected.add(0)
  const mock = mockBackend({
    ...lists.handlers,
    'model/view/file': () => viewed,
    'model/view/state': () => state,
    'model/contents/info': () => info,
    'model/files/index': nothing,
    'model/view/choose': nothing,
    'model/view/load': nothing,
    'settings/get': () => ({ ModelEditor_Contents_Node_Hierarchy: true }),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'model', view: 0, change: 'Active' })
  return { page, sent, changed }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('the files of a list', async () => {
  const { page, sent } = await setup(Files, {
    'model/files/set-alias': () => ({ saved: [], failed: [], warnings: [] }),
  })
  await expect.element(page.getByRole('option', { name: /c1000\* ?Ape/ })).toBeVisible()
  await page.getByRole('tab', { name: 'MODEL_SourceList_Tab_Assets' }).click()
  await vi.waitFor(() =>
    expect(sent('list/refresh').at(-1)).toMatchObject({ args: { view: 0, list: 'assets', text: '', exact: false } }),
  )
  await page.getByRole('option', { name: /c1010/ }).dblClick()
  await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([{ view: 0, file: 2, load: { kind: 'first' } }]))

  // The name is there also when the list doesn't show it
  await page.getByRole('option', { name: /c1010/ }).click({ button: 'right' })
  await item('MODEL_SourceList_Context_Action_Update_Alias_Header').click()
  const name = screen.getByRole('textbox', { name: 'MODEL_SourceList_Alias_Name' })
  await expect.element(name).toHaveValue('Hidden name')
  await name.fill('Bull')
  await screen.getByRole('textbox', { name: 'MODEL_SourceList_Alias_Name' }).click()
  ;(document.activeElement as HTMLElement).blur()
  await vi.waitFor(() => expect(sent('model/files/set-alias')).toEqual([{ file: 2, list: 'assets', name: 'Bull' }]))
})

test('what a link asks for is chosen once', async () => {
  const asked = { view: 0, file: 5, load: { kind: 'named' as const, name: 'o100', orFirst: true } }
  let now: ViewedFile = { ...viewed, asked }
  const { page, sent, changed } = await setup(Files, {
    'model/view/file': () => now,
    'model/view/choose': () => {
      now = { ...viewed, file: { id: 5, name: 'o100', path: '/asset/o100', list: 'assets' } }
      return null
    },
  })
  await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([asked]))
  changed()
  // The list that has the file
  await expect
    .element(page.getByRole('tab', { name: 'MODEL_SourceList_Tab_Assets' }))
    .toHaveAttribute('aria-selected', 'true')
  expect(sent('model/view/choose')).toHaveLength(1)
})

test('files are looked into for a command', async () => {
  let progress: { done: number; total: number; finished: boolean; version: number } | null = null
  const { page, sent } = await setup(Files, {
    'model/files/index': () => progress,
    'model/index-sidecars': () => {
      progress = { done: 3, total: 8, finished: false, version: 1 }
      return null
    },
  })
  await page.getByRole('textbox').fill('edge: c1')
  await vi.waitFor(() => expect(sent('model/index-sidecars')).toEqual([{ list: 'characters' }]))
  await expect.element(page.getByText('EDGE 3 of 8')).toBeVisible()
  progress = { done: 8, total: 8, finished: true, version: 2 }
  await expect.element(page.getByText(/EDGE/)).not.toBeInTheDocument()
  expect(sent('model/index-sidecars')).toHaveLength(1)
})

test('the models of a file', async () => {
  const { page, sent } = await setup(Models, { 'model/view/unload': nothing })
  await expect.element(page.getByRole('option', { name: /c1000\*.*\[2 steps\]/ })).toBeVisible()
  await page.getByRole('option', { name: /c1000_1/ }).click({ button: 'right' })
  await expect.element(item('MODEL_FileList_Context_Unload_Action')).toBeDisabled()
  await item('MODEL_FileList_Context_Load_Action').click()
  await vi.waitFor(() => expect(sent('model/view/load')).toEqual([{ view: 0, file: 1, name: 'c1000_1' }]))
  await page.getByRole('option', { name: /c1000\*/ }).click({ button: 'right' })
  await item('MODEL_FileList_Context_Unload_Action').click()
  await vi.waitFor(() => expect(sent('model/view/unload')).toEqual([{ view: 0 }]))
})

test('a file that cannot be read', async () => {
  const { page, sent } = await setup(Models, {
    'model/view/file': () => ({ ...viewed, models: null, error: 'The file is cut off' }),
  })
  await expect.element(page.getByText('The file is cut off')).toBeVisible()
  await page.getByRole('button', { name: /Retry/ }).click()
  await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([{ view: 0, file: 1, load: { kind: 'first' } }]))
})

test('objects are hidden one by one or by kind', async () => {
  const { page, sent } = await setup(Contents, { 'model/contents/set-visible': nothing })
  const seen = () => sent('model/contents/set-visible').at(-1)
  await page.getByRole('button', { name: 'Show or hide Master [100]' }).click()
  await vi.waitFor(() => expect(seen()).toEqual({ view: 0, object: 30, sameKind: false, visible: false }))
  await page.getByRole('button', { name: 'Show or hide Hand' }).click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect(seen()).toEqual({ view: 0, object: 21, sameKind: true, visible: true }))
  await page.getByRole('button', { name: 'MODEL_Contents_Toggle_Hide_All' }).click()
  await vi.waitFor(() => expect(seen()).toEqual({ view: 0, object: null, sameKind: false, visible: false }))
  // The eye is no click on its row
  expect(sent('list/select')).toEqual([])
})

test('the menus of the contents', async () => {
  const { page, sent } = await setup(Contents, {
    'model/object/add-dummy': () => changes,
    'model/object/move': () => changes,
    'model/view/reload': nothing,
  })
  const row = (name: RegExp) => page.getByRole('treeitem').filter({ hasText: name })
  await row(/Hand/).click({ button: 'right' })
  await item(/^MODEL_Tools_Action_Reorder_Top/).click()
  await vi.waitFor(() => expect(sent('model/object/move')).toEqual([{ view: 0, objects: null, to: 'top' }]))
  await row(/Hand/).click({ button: 'right' })
  await item('MODEL_Tools_Action_Add_Title').click()
  await item('MODEL_Tools_Action_Add_Dummy').click()
  await vi.waitFor(() => expect(sent('model/object/add-dummy')).toEqual([{ view: 0, point: null }]))

  await row(/c1000\*/).click({ button: 'right' })
  await item('MODEL_Root_Reload').click()
  await screen.getByRole('button', { name: 'MODEL_Root_Reload_Confirm_Yes' }).click()
  await vi.waitFor(() => expect(sent('model/view/reload')).toEqual([{ view: 0 }]))
})

test('bones and dummies are dropped on bones', async () => {
  const { page, sent } = await setup(Contents, {
    'model/object/reparent': () => changes,
    'model/object/attach': () => changes,
    'model/contents/reveal': nothing,
  })
  const row = (name: string) => page.getByRole('treeitem').filter({ hasText: name })
  await row('Hand').dropTo(row('Node (2)'))
  await vi.waitFor(() => expect(sent('model/object/reparent')).toEqual([{ view: 0, object: 21, bone: null }]))
  await row('Master [100]').dropTo(row('Hand'))
  await item('Attach to Hand').click()
  await vi.waitFor(() => expect(sent('model/object/attach')).toEqual([{ view: 0, object: 30, bone: 21 }]))
})

test('an error of a choice is told', async () => {
  const asked = { view: 0, file: 5, load: { kind: 'first' as const } }
  const { sent } = await setup(Files, {
    'model/view/file': () => ({ ...viewed, asked }),
    'model/view/choose': () => {
      throw new ApiError({ code: 'NotFound', message: 'It is gone', details: null })
    },
  })
  await vi.waitFor(() => expect(sent('model/view/choose')).toHaveLength(1))
})
