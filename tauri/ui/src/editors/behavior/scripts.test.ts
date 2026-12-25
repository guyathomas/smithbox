import type { Component } from 'svelte'
import { EditorView } from '@codemirror/view'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Event } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { BehaviorViewInfo } from '../../bindings/ed-havok/behavior_ui'
import type { BehaviorScripts, BehaviorScriptText, CheckedBehaviorScript } from '../../bindings/ed-havok/scripts'
import Panel from '../hkx/Panel.test.svelte'
import Contents from './ui/Contents.svelte'
import Mentions from './ui/Mentions.svelte'
import Script from './ui/Script.svelte'

setTexts({
  HAVOK_Script_Failed: "{0} couldn't be read: {1}",
  HAVOK_Script_Loading: 'Reading {0}',
  HAVOK_Script_Functions: 'Functions ({0})',
  HAVOK_Script_Find_Count: '{0} / {1}',
  HAVOK_Script_Check_Failed: '{0} errors, {1} warnings',
  HAVOK_Script_Check_Passed: 'Passed: {0}, {1}',
  HAVOK_Script_Check_At_Line: 'Line {0}: {1}',
  HAVOK_EventView_Scripts_Missing: '{0} missing',
  HAVOK_EventView_Scripts_Loading: 'Reading: {0}',
  HAVOK_EventView_Script_Mentions: 'Named: {0}',
  LUA_Script_Edit_Failed: 'Not taken: {0}',
})

const nothing = () => null
const text = 'function Update()\n  act(1)\nend\nfunction Stop()\n  act(2)\nend'
const script: BehaviorScriptText = {
  script: 71,
  name: 'c2010.hks',
  text,
  revision: 0,
  fromProject: false,
  isText: false,
  isAnnotated: true,
  functions: [
    { name: 'Update', line: 0 },
    { name: 'Stop', line: 3 },
  ],
  officialNames: 0,
}
const scripts: BehaviorScripts = {
  scripts: [
    { path: '/action/script/c2010.hks', name: 'c2010.hks', script: 71, error: null, isUnsaved: false },
    { path: '/action/script/c9997.hks', name: 'c9997.hks', script: 72, error: null, isUnsaved: false },
  ],
  shown: 0,
  jump: null,
  canGoBack: false,
  unread: null,
}
const behavior: BehaviorViewInfo = {
  doc: 6,
  contents: 'Events',
  hasSelectors: true,
  active: null,
  jumps: 0,
  canGoBack: false,
  canGoForward: false,
  events: 2,
  hasDuplicateEvents: false,
  shared: null,
  modifiers: [],
  animations: { character: 'c2010', unread: null, timeActs: 0, files: 0, error: null },
  hasBasePoses: false,
  isRegistering: false,
  uncompared: null,
}

let project = 2950
async function setup(of: Component<Record<string, never>>, start: Partial<BehaviorScripts>, more: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const state = { scripts: { ...scripts, ...start }, script }
  const mock = mockBackend({
    'behavior/scripts': () => state.scripts,
    'behavior/script': () => state.script,
    'behavior/script/suggest': () => [],
    'behavior/view/info': () => behavior,
    'havok/view/info': nothing as never,
    'settings/get': () => ({}),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'behavior/script' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const emit = (event: object) => mock.emit({ project: id, ...event } as Event)
  const changed = (more: Partial<BehaviorScripts>) => {
    state.scripts = { ...state.scripts, ...more }
    emit({ kind: 'view-changed', editor: 'behavior', view: 0, change: 'Filter' })
  }
  return { mock, sent, emit, changed, state }
}
const button = (name: string | RegExp) => screen.getByRole('button', { name, exact: true })
async function editorOf() {
  await expect.element(screen.getByRole('textbox', { name: 'HAVOK_Window_Script' })).toBeVisible()
  return EditorView.findFromDOM(document.querySelector<HTMLElement>('.cm-editor')!)!
}
const caretLine = (editor: EditorView) => editor.state.doc.lineAt(editor.state.selection.main.head).number

test('scripts are read once, and one that failed says why', async () => {
  const unread = { ...scripts.scripts[0]!, script: null }
  const { sent, changed } = await setup(Script, { scripts: [unread], unread: 21 }, { 'behavior/scripts/load': nothing })
  await expect.element(screen.getByText('Reading c2010.hks').first()).toBeVisible()
  changed({})
  await expect.poll(() => sent('behavior/scripts').length).toBeGreaterThan(1)
  expect(sent('behavior/scripts/load')).toEqual([{ view: 0, again: false }])
  changed({ scripts: [{ ...unread, error: 'Cut off' }], unread: null })
  await expect.element(screen.getByText("c2010.hks couldn't be read: Cut off")).toBeVisible()
  changed({ scripts: [] })
  await expect.element(screen.getByText('HAVOK_Script_None')).toBeVisible()
})

test('a script is read until editing is turned on, and reverted', async () => {
  const { sent, emit, state, changed } = await setup(
    Script,
    {},
    {
      'behavior/script/apply': ({ text }) => {
        state.script = { ...script, text, revision: 1 }
        return { isChanged: true, revision: 1 }
      },
      'behavior/script/revert': nothing,
    },
  )
  const editor = await editorOf()
  await expect.element(screen.getByText('HAVOK_Script_From_Game · HAVOK_Script_Decompiled_Annotated')).toBeVisible()
  await expect.element(button('HAVOK_Script_Revert')).toHaveAttribute('aria-disabled', 'true')
  editor.focus()
  await userEvent.keyboard('9')
  expect(editor.state.doc.toString()).toBe(text)
  await button('HAVOK_Script_Edit').click()
  editor.focus()
  await userEvent.keyboard('9')
  await button('HAVOK_Script_Read').click()
  const applied = { view: 0, script: 71, text: `9${text}`, revision: 0, follows: false }
  await vi.waitFor(() => expect(sent('behavior/script/apply')).toEqual([applied]))
  emit({ kind: 'doc-changed', docs: [71], cause: { kind: 'Edit' } })
  changed({ scripts: [{ ...scripts.scripts[0]!, isUnsaved: true }, scripts.scripts[1]!] })
  await expect.element(screen.getByText('HAVOK_Script_Unsaved', { exact: true })).toBeVisible()
  await button('HAVOK_Script_Revert').click()
  await vi.waitFor(() => expect(sent('behavior/script/revert')).toEqual([{ view: 0, script: 71 }]))
})

test('functions, other scripts and matches are gone to, and back', async () => {
  const { sent, changed } = await setup(
    Script,
    {},
    { 'behavior/script/show': nothing, 'behavior/script/back': nothing },
  )
  const editor = await editorOf()
  await screen.getByRole('combobox', { name: /^HAVOK_EventView_Script_Column_Function/ }).click()
  await screen.getByRole('option', { name: 'Stop' }).click()
  const own = '/action/script/c2010.hks'
  await vi.waitFor(() => expect(sent('behavior/script/show')).toEqual([{ view: 0, path: own, line: 3, from: 0 }]))
  changed({ jump: { line: 3, number: 1 }, canGoBack: true })
  await vi.waitFor(() => expect(caretLine(editor)).toBe(4))
  await button('HAVOK_Cog_Back').click()
  await vi.waitFor(() => expect(sent('behavior/script/back')).toEqual([{ view: 0 }]))

  const find = screen.getByRole('textbox', { name: 'HAVOK_Script_Find_Hint' })
  await find.fill('ACT(')
  await expect.element(screen.getByText('0 / 2')).toBeVisible()
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(caretLine(editor)).toBe(2))
  await button('HAVOK_Script_Find_Previous').click()
  await expect.element(screen.getByText('2 / 2')).toBeVisible()
  expect(caretLine(editor)).toBe(5)

  await screen.getByRole('combobox', { name: /^HAVOK_Window_Script/ }).click()
  await screen.getByRole('option', { name: 'c9997.hks' }).click()
  const other = { view: 0, path: '/action/script/c9997.hks', line: null, from: 4 }
  await vi.waitFor(() => expect(sent('behavior/script/show').at(-1)).toEqual(other))
})

test('a check lists its problems until the text is another', async () => {
  const result: CheckedBehaviorScript = {
    script: 71,
    revision: 0,
    problems: [
      { severity: 'Error', line: 5, message: 'Odd' },
      { severity: 'Warning', line: null, message: 'From the game: x' },
    ],
    functions: 2,
    names: 3,
    seconds: 0.012,
  }
  const { sent, emit, state } = await setup(
    Script,
    {},
    { 'behavior/script/check': () => result, 'behavior/script/show': nothing },
  )
  await editorOf()
  await button('HAVOK_Script_Check').click()
  await expect.element(screen.getByText('1 errors, 1 warnings')).toBeVisible()
  await expect.element(screen.getByText('From the game: x')).toBeVisible()
  await vi.waitFor(() => expect(document.querySelectorAll('.script [class*="error"]').length).toBeGreaterThan(0))
  await button('Line 5: Odd').click()
  await vi.waitFor(() => expect(sent('behavior/script/show').at(-1)).toMatchObject({ line: 4 }))
  state.script = { ...script, revision: 1 }
  emit({ kind: 'doc-changed', docs: [71], cause: { kind: 'Edit' } })
  await expect.element(screen.getByText('1 errors, 1 warnings')).not.toBeInTheDocument()
})

test('the scripts are read again with other names', async () => {
  const { sent, state } = await setup(
    Script,
    {},
    { 'behavior/scripts/load': nothing, 'settings/set': nothing, 'behavior/script/name-official': () => 1 },
  )
  await editorOf()
  await screen.getByRole('button', { name: 'EDITOR_CogMenu_TT' }).click()
  await screen.getByRole('menuitemcheckbox', { name: 'HAVOK_Script_Annotate' }).click()
  await vi.waitFor(() => expect(sent('behavior/scripts/load')).toEqual([{ view: 0, again: true }]))
  expect(sent('settings/set')).toEqual([{ values: { BehaviorEditor_Script_Annotate: true } }])
  expect(state.script.officialNames).toBe(0)
})

test('the events say what the scripts have about them', async () => {
  const lists = fakeLists({
    'behavior/names': [
      { id: 41, cells: ['1', 'W_Idle', 'x2 uses', '', '1'] },
      { id: 42, cells: ['3', 'W_Move', '', '', ''] },
    ],
  })
  const events = {
    scripts: 'c2010.hks',
    isRead: false,
    missing: ['W_Nowhere'],
    missingCount: 1,
    mentions: null,
    hasMore: false,
    naming: '',
  }
  const { changed } = await setup(
    Contents,
    {},
    { ...lists.handlers, 'behavior/scripts/events': () => events, 'behavior/changes/load': nothing },
  )
  await expect.element(screen.getByText('Reading: c2010.hks')).toBeVisible()
  await expect.element(screen.getByText('HAVOK_EventView_Script_Tag')).toBeVisible()
  events.isRead = true
  changed({})
  await expect.element(screen.getByText('1 missing')).toBeVisible()
  await screen.getByRole('combobox').click()
  await expect.element(screen.getByRole('option', { name: 'HAVOK_EventView_Filter_NotNamedByScript' })).toBeVisible()
  await userEvent.keyboard('{Escape}')
})

test('a line that names an event opens the script', async () => {
  const mention = { path: '/action/script/c2010.hks', name: 'c2010.hks', line: 4, function: 'Stop', text: 'act(2)' }
  const { sent } = await setup(
    Mentions,
    {},
    {
      'behavior/scripts/events': () => ({
        scripts: 'c2010.hks',
        isRead: true,
        missing: [],
        missingCount: 0,
        mentions: [mention],
        hasMore: true,
        naming: 'c2010.hks',
      }),
      'behavior/script/show': nothing,
    },
  )
  await expect.element(screen.getByText('Named: 1+')).toBeVisible()
  await button('c2010.hks:5').click()
  const shown = { view: 0, path: '/action/script/c2010.hks', line: 4, from: null }
  await vi.waitFor(() => expect(sent('behavior/script/show')).toEqual([shown]))
})
