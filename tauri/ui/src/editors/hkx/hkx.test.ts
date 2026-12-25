import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { HavokViewInfo, ShowHavok } from '../../bindings/ed-havok/editor_ui'
import Panel from './Panel.test.svelte'
import Binders from './ui/Binders.svelte'
import Categories from './ui/Categories.svelte'
import Contents from './ui/Contents.svelte'
import Files from './ui/Files.svelte'

setTexts({
  BHV_Havok_Indexing: 'Reading {0} of {1}',
  HAVOK_FileView_Hidden_Files: '{0} not shown',
  HAVOK_FileView_Selection_Count: '{0} selected',
  HAVOK_UI_Reading: 'Reading {0}',
})

const nothing = () => null
const shown: HavokViewInfo = {
  category: 'Character',
  binder: { path: '/chr/c0000.chrbnd.dcx', row: 1, name: 'c0000', doc: 5, isLoose: false },
  file: { file: 21, row: 21, name: 'a', path: 'chr/a.hkx', doc: 6, isBehavior: false },
  picked: [21],
  compressed: 0,
  hidden: 0,
  error: null,
  asked: null,
  canPaste: false,
  jumps: 0,
  needsStatuses: false,
  compressions: ['DCX_KRAK', 'DCX_DFLT_10000_24_9'],
  index: null,
}

let project = 990
async function setup(
  of: Component<Record<string, never>>,
  panel: string,
  info: Partial<HavokViewInfo> = {},
  more: MockHandlers = {},
) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'havok/binders': [
      { id: 1, cells: ['c0000', 'Player', '', '/chr/c0000.chrbnd.dcx'] },
      { id: 2, cells: ['c1000', 'Enemy', '1', '/chr/c1000.chrbnd.dcx'] },
    ],
    'havok/files': [
      { id: 21, cells: ['a', '', '', 'chr/a.hkx', 'a'] },
      { id: 22, cells: ['b', '', '1', 'chr/b.hkx.dcx', 'b'] },
    ],
    'havok/behavior-files': [{ id: 31, cells: ['c0000', 'Player', '', 'Behaviors/c0000.hkx', 'c0000'] }],
    'havok/outline': [
      { id: 41, cells: ['hkRootLevelContainer', '', ''], open: true },
      { id: 42, cells: ['First', 'hkbBehaviorGraph', ''], depth: 1 },
    ],
  })
  lists.selected.add(21)
  const state = { info: { ...shown, ...info } }
  const mock = mockBackend({
    ...lists.handlers,
    'havok/view/info': () => state.info,
    'settings/get': () => ({}),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => {
    const [editor] = panel.split('/')
    mock.emit({ kind: 'view-changed', project: id, editor: editor!, view: 0, change: 'Active' })
  }
  return { mock, lists, sent, state, changed }
}

test('a category is chosen', async () => {
  const { sent } = await setup(Categories, 'hkx/categories', {}, { 'havok/view/category': nothing })
  await expect.element(screen.getByRole('radio', { name: 'HAVOK_ENUM_HavokCategoryMode_Character' })).toBeChecked()
  expect(screen.getByRole('radio').elements()).toHaveLength(8)
  await screen.getByText('HAVOK_ENUM_HavokCategoryMode_Rumble').click()
  await expect.poll(() => sent('havok/view/category')).toEqual([{ view: 0, category: 'Rumble' }])
})

test('the types of collisions are offered for collisions only', async () => {
  const { state, changed, sent } = await setup(Binders, 'hkx/binders', {}, { 'settings/set': nothing })
  await expect.element(screen.getByRole('option').filter({ hasText: 'c1000*' })).toBeVisible()
  const cog = screen.getByRole('button', { name: 'HAVOK_UI_Options' })
  await cog.click()
  await expect.element(screen.getByText('HAVOK_Cog_Full_Paths')).toBeVisible()
  expect(screen.getByText('HAVOK_Cog_Collision_Type').elements()).toHaveLength(0)
  await userEvent.keyboard('{Escape}')
  state.info = { ...shown, category: 'Map_Collision' }
  changed()
  await expect.poll(() => sent('havok/view/info').length).toBeGreaterThan(1)
  await cog.click()
  await screen.getByText('HAVOK_Cog_Collision_Type').click()
  await screen.getByText('HAVOK_FileView_FilePath_Collision_Type_Filter_High').click()
  await expect
    .poll(() => JSON.stringify(sent('settings/set')))
    .toContain('"HavokEditor_FileList_Collision_Type_Filter":2')
})

test('what a click asks for is read once, and an error is shown', async () => {
  const asked: ShowHavok = {
    editor: 'hkx',
    view: 0,
    category: 'Character',
    binder: '/chr/c0000.chrbnd.dcx',
    file: { kind: 'file', file: 21 },
  }
  const file = { ...shown.file!, doc: null }
  const { state, changed, sent } = await setup(Files, 'hkx/files', { asked, file }, { 'havok/view/show': nothing })
  await expect.poll(() => sent('havok/view/show')).toEqual([asked])
  state.info = { ...shown, file, error: { code: 'Io', message: 'It is torn', details: null } as never }
  changed()
  await expect.element(screen.getByText('It is torn')).toBeVisible()
  expect(sent('havok/view/show')).toHaveLength(1)
})

test('files are copied, pasted, renamed and compressed', async () => {
  const change = (_: unknown) => 1
  const handlers = { 'havok/files/copy': nothing, 'havok/files/change': change, 'havok/files/compare': nothing }
  const more = { canPaste: true, hidden: 3, picked: [21, 22], compressed: 1, needsStatuses: true }
  const { sent } = await setup(Files, 'hkx/files', more, handlers)
  await expect.element(screen.getByText('3 not shown')).toBeVisible()
  await expect.element(screen.getByText('2 selected')).toBeVisible()
  await expect.poll(() => sent('havok/files/compare')).toHaveLength(1)
  const edits = () => sent('havok/files/change').map((args) => (args as { edit: unknown }).edit)
  const open = () => screen.getByRole('option').first().click({ button: 'right' })

  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Copy', { exact: true }).click()
  await expect.poll(() => sent('havok/files/copy')).toEqual([{ editor: 'hkx', view: 0 }])
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Paste', { exact: true }).click()
  await expect.poll(edits).toEqual([{ kind: 'paste' }])
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Compress', { exact: true }).click()
  await expect.poll(edits).toHaveLength(2)
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_ChangeCompression', { exact: true }).click()
  await screen.getByText('DCX_DFLT_10000_24_9').click()
  await expect.poll(edits).toContainEqual({ kind: 'recompress', compression: 'DCX_DFLT_10000_24_9' })
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Rename', { exact: true }).click()
  const name = screen.getByRole('textbox', { name: 'HAVOK_UI_New_Name' })
  await expect.element(name).toHaveValue('a')
  await name.fill('hero')
  await userEvent.keyboard('{Enter}')
  await expect.poll(edits).toContainEqual({ kind: 'rename', path: 'chr/a.hkx', name: 'hero' })
})

test('files are inserted and exported', async () => {
  const { sent } = await setup(
    Files,
    'hkx/files',
    {},
    {
      'havok/files/change': () => 1,
      'havok/files/export': () => 1,
      'platform/pick-files': () => ['/x/c.hkx'],
      'platform/pick-folder': () => '/out',
    },
  )
  const open = () => screen.getByRole('option').first().click({ button: 'right' })
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Insert', { exact: true }).click()
  const insert = { kind: 'insert', paths: ['/x/c.hkx'] }
  await expect.poll(() => sent('havok/files/change')).toEqual([{ editor: 'hkx', view: 0, edit: insert }])
  await open()
  await screen.getByText('HAVOK_FileView_ContextAction_Export', { exact: true }).click()
  await expect.poll(() => sent('havok/files/export')).toEqual([{ editor: 'hkx', view: 0, folder: '/out' }])
})

test('a loose file is only copied and exported', async () => {
  await setup(Files, 'hkx/files', { canPaste: true, binder: { ...shown.binder!, isLoose: true } })
  await screen.getByRole('option').first().click({ button: 'right' })
  const item = (name: string) => screen.getByRole('menuitem', { name: new RegExp(`ContextAction_${name}(?![A-Za-z])`) })
  await expect.element(item('Delete')).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item('Paste')).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item('Copy')).not.toHaveAttribute('aria-disabled', 'true')
  await expect.element(item('Export')).not.toHaveAttribute('aria-disabled', 'true')
})

test('the Behavior Editor finds the files of all binders', async () => {
  const { sent } = await setup(
    Files,
    'behavior/files',
    { index: { done: 1, total: 4 } },
    { 'havok/behavior-files/index': nothing },
  )
  await expect.element(screen.getByText('Reading 1 of 4')).toBeVisible()
  await expect.element(screen.getByRole('option').filter({ hasText: 'Player' })).toBeVisible()
  await expect.poll(() => sent('havok/behavior-files/index')).toHaveLength(1)
})

test('the objects of a file are opened and closed', async () => {
  const { sent, state, changed } = await setup(Contents, 'hkx/contents', {}, { 'havok/outline/open': nothing })
  const root = screen.getByRole('treeitem').filter({ hasText: 'hkRootLevelContainer' })
  await expect.element(root).toBeVisible()
  await root.click()
  await userEvent.keyboard('{ArrowLeft}')
  await expect.poll(() => sent('havok/outline/open')).toEqual([{ editor: 'hkx', view: 0, row: 41, open: false }])
  state.info = { ...shown, file: null }
  changed()
  await expect.element(screen.getByText('HAVOK_FileOutline_No_File')).toBeVisible()
})
