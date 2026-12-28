import { EditorView } from '@codemirror/view'
import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { LuaOutline, LuaScriptText, LuaViewPanel } from '../../bindings/ed-lua/editor'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { menus } from '$lib/shell/define'
import Panel from './Panel.test.svelte'
import Outline from './tools/Outline.svelte'
import './tools/panels'
import Search from './tools/Search.svelte'
import FileList from './ui/FileList.svelte'
import './ui/panels'
import Script from './ui/Script.svelte'

setTexts({
  LUA_GlobalSearch_Results: '{0} lines in {1} scripts',
  LUA_Outline_Use: 'Line {0}: {1}',
  LUA_Script_Search_All: "Search all for '{0}'",
  LUA_Script_Discarded: '{0} is lost: {1}',
  LUA_Script_Edit_Failed: 'Not taken: {0}',
  LUA_FileList_Character_TT: 'Of {0}',
})

const panel: LuaViewPanel = {
  version: 1,
  container: { container: 2, name: '430000_battle', kind: 'Battle', isLeaf: true, read: true, problem: null },
  script: { script: 20, name: '430000_battle.lua', kind: 'Battle', read: true, problem: null },
  search: { text: '', exact: false },
  jump: null,
}
const script: LuaScriptText = {
  script: 20,
  title: '430000_battle / 430000_battle.lua',
  revision: 3,
  text: 'function Knight_Act01(ai, goal)\n  goal:AddSubGoal(GOAL_COMMON_Attack, 10, 3004)\nend\n',
  isBytecode: true,
  isUnsaved: false,
  isIncomplete: false,
  problems: [],
}

let project = 800
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  const lists = fakeLists({
    'lua/files': [
      { id: 900, cells: ['Battle (1)'], heading: true, open: true },
      {
        id: 2,
        cells: ['430000_battle', '*', 'c4300', 'Knight', 'Bob (+2)', '1  Bob', '', '', 'Only the game', 'Battle'],
        depth: 1,
      },
      { id: 901, cells: ['Maps (1)'], heading: true, open: true },
      { id: 3, cells: ['m30_00_00_00', '', '', '', '', '', 'Broken', '', '', 'Map'], depth: 1, open: false },
    ],
    'lua/search': [
      { id: 100, cells: ['430000_battle', '2 lines', '*'], open: true },
      { id: 0, cells: ['7', 'ai:', 'GetDist', '(1)', '1'], depth: 1 },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'lua/view': () => panel,
    'lua/view/open': () => null,
    'lua/names/read': () => null,
    'lua/suggest': () => [
      { name: 'GetDist', kind: 'Method', detail: 'ai:GetDist(target)' },
      { name: 'GetLibrary', kind: 'Function', detail: 'GetLibrary()' },
    ],
    'lua/script': () => script,
    'lua/delete/plan': () => ({ refusal: null, hint: '', goals: [], constants: [], suggestsConstants: false }),
    'settings/get': () => ({ LuaEditor_File_List_Display_Users: true, LuaEditor_Show_Line_Numbers: true }),
    ...more,
  })
  const page = await render(Panel, { of, project: ++project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { page, mock, sent }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('the files with who uses their goals', async () => {
  const { page, sent } = await setup(FileList, { 'lua/files/unfold': () => null, 'lua/open': () => null })
  const row = page.getByRole('treeitem', { name: /430000_battle/ })
  await expect.element(row).toHaveTextContent('430000_battle* c4300 Knight Bob (+2)')
  // A binder is read once it is opened
  await page.getByRole('treeitem', { name: /m30/ }).click()
  await userEvent.keyboard('{ArrowRight}')
  await vi.waitFor(() => expect(sent('lua/open')).toEqual([{ container: 3 }]))
  expect(sent('lua/files/unfold')).toEqual([{ row: 3, open: true }])

  await row.click({ button: 'right' })
  await expect.element(item('LUA_Struct_Delete')).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item('LUA_Struct_Duplicate')).not.toHaveAttribute('aria-disabled', 'true')
})

test('a copy of a script', async () => {
  const { page, sent } = await setup(FileList, {
    'lua/new/prepare': () => null,
    'lua/new/id': () => 430001,
    'lua/new/plan': ({ id }) => ({
      refusal: id === '5' ? 'It is taken' : null,
      adds: [`${id}_battle.lua`],
      withoutGoal: false,
    }),
    'lua/new/apply': () => 21,
  })
  await page.getByRole('treeitem', { name: /430000_battle/ }).click({ button: 'right' })
  await item('LUA_Struct_Duplicate').click()
  const box = screen.getByRole('dialog')
  const id = box.getByRole('textbox')
  await expect.element(id).toHaveValue('430001')
  await expect.element(box.getByText('430001_battle.lua')).toBeVisible()
  const apply = box.getByRole('button', { name: 'LUA_Struct_Duplicate_Button' })
  await id.fill('5')
  await expect.element(box.getByRole('alert')).toHaveTextContent('It is taken')
  await id.fill('430500')
  await expect.element(box.getByText('430500_battle.lua')).toBeVisible()
  await apply.click()
  await expect.element(box).not.toBeInTheDocument()
  const of = { copyOf: 20, kind: 'Battle', into: null }
  expect(sent('lua/new/apply')).toEqual([{ of, id: '430500', name: 'NewGoal' }])
})

test('an ID typed before the suggested one comes stays', async () => {
  let answer = (_: number) => {}
  const { page } = await setup(FileList, {
    'lua/new/prepare': () => null,
    'lua/new/id': () => new Promise<number>((resolve) => (answer = resolve)),
    'lua/new/plan': ({ id }) => ({ refusal: null, adds: [`${id}_battle.lua`], withoutGoal: false }),
  })
  await page.getByRole('treeitem', { name: /430000_battle/ }).click({ button: 'right' })
  await item('LUA_Struct_Duplicate').click()
  const box = screen.getByRole('dialog')
  await box.getByRole('textbox').fill('430500')
  await expect.element(box.getByText('430500_battle.lua')).toBeVisible()
  answer(430001)
  await new Promise((resolve) => setTimeout(resolve, 50))
  await expect.element(box.getByText('430500_battle.lua')).toBeVisible()
})

test('a new script in a map has the kind that is chosen', async () => {
  const { page, sent } = await setup(FileList, {
    'lua/view': () => ({
      ...panel,
      container: { container: 3, name: 'm30', kind: 'Map', isLeaf: false, read: true, problem: null },
      script: null,
    }),
    'lua/new/prepare': () => null,
    'lua/new/id': ({ kind }) => (kind === 'Logic' ? 7 : 5),
    'lua/new/plan': () => ({ refusal: null, adds: [], withoutGoal: true }),
    'lua/new/apply': () => 21,
  })
  await page.getByRole('button', { name: 'LUA_FileList_New_TT' }).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByLabelText('LUA_Struct_Id_Header')).toHaveValue('5')
  await expect.element(box.getByText('LUA_Struct_No_Goal_Found')).toBeVisible()
  await box.getByRole('combobox').click()
  await screen.getByRole('option', { name: 'LUA_FileList_Kind_Logic' }).click()
  await expect.element(box.getByLabelText('LUA_Struct_Id_Header')).toHaveValue('7')
  await box.getByRole('button', { name: 'LUA_Struct_Create_Button' }).click()
  await vi.waitFor(() => expect(sent('lua/new/apply')).toHaveLength(1))
  expect(sent('lua/new/apply')[0]).toEqual({ of: { copyOf: null, kind: 'Logic', into: 3 }, id: '7', name: 'NewGoal' })
})

test('what goes with a deleted script', async () => {
  const { sent } = await setup(Script, {
    'lua/delete/plan': () => ({
      refusal: null,
      hint: 'It goes away',
      goals: ['Goal 5'],
      constants: ['GOAL_X = 5'],
      suggestsConstants: true,
    }),
    'lua/delete/apply': () => null,
  })
  const edit = [...menus.values()].find(({ editor }) => editor === 'lua')!.edit!
  const labels = edit(null!).map((entry) => (typeof entry === 'object' && 'label' in entry ? entry.label : ''))
  expect(labels).toEqual(['LUA_Edit_Toggle_Editing', '', 'LUA_Struct_New', 'LUA_Struct_Duplicate', 'LUA_Struct_Delete'])
  await screen.getByRole('button', { name: 'EDITOR_CogMenu_TT' }).click()
  await item('LUA_Struct_Delete').click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByText('Goal 5')).toBeVisible()
  await expect.element(box.getByRole('checkbox')).toBeChecked()
  await box.getByRole('checkbox').click()
  await box.getByRole('button', { name: 'LUA_Struct_Delete', exact: true }).click()
  await vi.waitFor(() => expect(sent('lua/delete/apply')).toEqual([{ script: 20, constants: false }]))
})

async function setupScript(more: MockHandlers = {}) {
  const all = await setup(Script, more)
  const box = all.page.getByRole('textbox', { name: 'LUA_Window_Script' })
  await expect.element(box).toBeVisible()
  const editor = EditorView.findFromDOM(all.page.container.querySelector<HTMLElement>('.cm-editor')!)!
  const click = async (word: string, options: { modifiers?: ['ControlOrMeta']; button?: 'right' } = {}) => {
    const place = editor.coordsForChar(editor.state.doc.toString().indexOf(word))!
    const { left, top } = editor.contentDOM.getBoundingClientRect()
    const position = { x: place.left - left + 2, y: (place.top + place.bottom) / 2 - top }
    await userEvent.click(editor.contentDOM, { position, ...options })
  }
  return { ...all, editor, click }
}
const caretLine = (editor: EditorView) => editor.state.doc.lineAt(editor.state.selection.main.head).number

test('a script is read until editing is turned on', async () => {
  let shown = script
  const { page, mock, sent, click, editor } = await setupScript({
    'lua/script': () => shown,
    'lua/script/apply': ({ text }) => {
      shown = { ...script, revision: 4, text, isUnsaved: true, problems: [{ line: 1, column: 2, message: 'Odd' }] }
      return { state: 'Applied', revision: 4 }
    },
  })
  await expect.element(page.getByText('LUA_Script_State_Bytecode', { exact: true })).toBeVisible()
  await click('GOAL_COMMON')
  await userEvent.keyboard('9')
  expect(editor.state.doc.toString()).toBe(script.text)

  await page.getByRole('button', { name: 'LUA_Script_Button_Edit' }).click()
  await click('GOAL_COMMON')
  await userEvent.keyboard('9')
  await expect.element(page.getByText('LUA_Script_Not_Applied', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'LUA_Script_Button_Read' }).click()
  const typed = script.text.replace('GOAL', '9GOAL')
  await vi.waitFor(() =>
    expect(sent('lua/script/apply')).toEqual([{ script: 20, text: typed, revision: 3, follows: false }]),
  )
  mock.emit({ kind: 'files-changed', project } as never)
  await expect.element(page.getByText('LUA_Script_State_Unsaved')).toBeVisible()
  await page.getByRole('button', { name: 'Odd' }).click()
  expect(caretLine(editor)).toBe(2)
})

test('a refused text stays', async () => {
  const { page, click, editor } = await setupScript({
    'lua/script/apply': () => Promise.reject(new Error('Changed elsewhere')),
  })
  await page.getByRole('button', { name: 'LUA_Script_Button_Edit' }).click()
  await click('GOAL_COMMON')
  await userEvent.keyboard('9')
  editor.contentDOM.blur()
  await expect.element(page.getByRole('alert')).toHaveTextContent('Not taken: Changed elsewhere')
  expect(editor.state.doc.toString()).toContain('9GOAL')
})

test('links, jumps and the search for a word', async () => {
  let shown = panel
  const { sent, click, mock, editor } = await setupScript({
    'lua/view': () => shown,
    'lua/definition/go': () => null,
    'lua/search/run': () => null,
  })
  await click('GOAL_COMMON', { modifiers: ['ControlOrMeta'] })
  await vi.waitFor(() => expect(sent('lua/definition/go')).toEqual([{ script: 20, name: 'GOAL_COMMON_Attack' }]))
  shown = { ...panel, version: 2, jump: { script: 20, line: 3, number: 1 } }
  mock.emit({ kind: 'view-changed', project, editor: 'lua', view: 0, change: 'Selection' })
  await vi.waitFor(() => expect(caretLine(editor)).toBe(3))

  await click('3004', { button: 'right' })
  await item("Search all for '3004'").click()
  await vi.waitFor(() => expect(sent('lua/search/run')).toHaveLength(1))
  expect(sent('lua/search/run')[0]).toMatchObject({ text: '3004', wholeWord: true, matchCase: true, regex: false })
})

test('suggestions fit what stands before them', async () => {
  const { page, click } = await setupScript()
  await page.getByRole('button', { name: 'LUA_Script_Button_Edit' }).click()
  await click('GOAL_COMMON')
  await userEvent.keyboard('ai:Get')
  await expect.element(screen.getByRole('option', { name: /GetDist/ })).toBeVisible()
  await expect.element(screen.getByRole('option', { name: /GetLibrary/ })).not.toBeInTheDocument()
  await userEvent.keyboard('{Escape} GetL')
  await expect.element(screen.getByRole('option', { name: /GetLibrary/ })).toBeVisible()
})

test('what cannot be read says why', async () => {
  const container = { ...panel.container!, read: false, problem: 'No binder' }
  const { page, sent } = await setup(Script, { 'lua/view': () => ({ ...panel, container, script: null }) })
  await expect.element(page.getByText('No binder')).toBeVisible()
  expect(sent('lua/view/open')).toEqual([])
})

test('global search', async () => {
  const { page, sent } = await setup(Search, {
    'lua/search/run': () => null,
    'lua/search/state': () => ({ run: 1, lines: 1, scripts: 1, truncated: false }),
    'lua/search/fold': () => null,
    'lua/search/clear': () => null,
  })
  await page.getByRole('checkbox', { name: 'LUA_GlobalSearch_Regex' }).click()
  await page.getByRole('textbox', { name: 'LUA_GlobalSearch_Text' }).fill('GetDist')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('lua/search/run').at(-1)).toMatchObject({ text: 'GetDist', regex: true }))
  await expect.element(page.getByRole('status')).toHaveTextContent('1 lines in 1 scripts')
  await expect.element(page.getByRole('treeitem', { name: /ai:GetDist\(1\)/ })).toHaveTextContent('7: ai:GetDist(1)')
  await page.getByRole('button', { name: 'LUA_GlobalSearch_Collapse_All' }).click()
  await vi.waitFor(() => expect(sent('lua/search/fold')).toEqual([{ row: null, open: false }]))
  await page.getByRole('button', { name: 'LUA_GlobalSearch_Clear' }).click()
  await vi.waitFor(() => expect(sent('lua/search/clear')).toHaveLength(1))
  await expect.element(page.getByRole('textbox', { name: 'LUA_GlobalSearch_Text' })).toHaveValue('')
})

const outline: LuaOutline = {
  isValid: true,
  definitions: [
    { name: 'Knight_Act01', line: 1, isFunction: true, isTopLevel: true },
    { name: 'SPEED', line: 9, isFunction: false, isTopLevel: true },
  ],
  spEffects: [
    {
      id: '5020',
      name: 'Rage',
      uses: [
        { line: 2, call: 'HasSpecialEffectId' },
        { line: 6, call: 'HasSpecialEffectId' },
      ],
    },
  ],
  animations: [],
  character: null,
}
test('the outline and its links', async () => {
  const { page, sent } = await setup(Outline, {
    'lua/outline': () => outline,
    'lua/view/show-line': () => null,
    'project/navigate': () => null,
  })
  await page.getByRole('button', { name: 'Knight_Act01' }).click()
  await expect.element(page.getByText('SPEED =')).not.toBeInTheDocument()
  await page.getByRole('checkbox', { name: 'LUA_Outline_Show_Values' }).click()
  await expect.element(page.getByText('SPEED =')).toBeVisible()
  await page.getByRole('tab', { name: 'LUA_Outline_Tab_SpEffects' }).click()
  // Each click shows the next
  const effect = page.getByRole('button', { name: /5020/ })
  await expect.element(effect).toHaveTextContent('5020 Rage (2)')
  for (let click = 0; click < 3; click++) await effect.click()
  await vi.waitFor(() => expect(sent('lua/view/show-line')).toHaveLength(4))
  expect(sent('lua/view/show-line')).toEqual([1, 2, 6, 2].map((line) => ({ script: 20, line })))
  await effect.click({ button: 'right' })
  await expect.element(item('Line 6: HasSpecialEffectId')).toBeVisible()
  await item('LUA_Outline_Go_Param').click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['param/select/-1/SpEffectParam/5020']))
  await page.getByRole('tab', { name: 'LUA_Outline_Tab_Animations' }).click()
  await expect.element(page.getByText('LUA_Outline_No_Animations')).toBeVisible()
})
