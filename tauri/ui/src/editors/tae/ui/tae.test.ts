import type { Component } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { openPanel, shell } from '$lib/shell'
import type { Changes } from '../../../bindings/contract'
import type { FoundState } from '../../../bindings/ed-tae/tae_edit'
import type { TimeActPanels } from '../../../bindings/ed-tae/ui'
import History from '../tools/History.svelte'
import SearchTool from '../tools/SearchTool.svelte'
import AnimationList from './AnimationList.svelte'
import Panel from './Panel.test.svelte'
import { checkBeforeSave } from './save-check'
import { listOutdated, sourcesOutdated } from './shared.svelte'
import SourceList from './SourceList.svelte'
import TimeActList from './TimeActList.svelte'

vi.mock('$lib/shell', async (original) => ({
  ...(await original<typeof import('$lib/shell')>()),
  openPanel: vi.fn(),
}))

setTexts({
  TAE_AnimationWindow_Change_ID_Becomes: 'Becomes {0}',
  TAE_AnimationWindow_Context_Paste_Named: 'Paste {0}',
  TAE_AnimationWindow_Dialog_Import_Replace: 'Replace {0}?',
  TAE_AnimationWindow_Dialog_Import_Other_Types: 'Not for {1}',
  TAE_SaveCheck_Dialog: '{0} problems, {1} to fix\n{2}',
  TAE_SearchTool_Results: '{0} results',
  TAE_SelectionWindow_Dialog_Import_Replace: '{0} is there',
  TAE_SelectionWindow_Dialog_Overwrite_File: 'Overwrite {0}?',
  TAE_SourceWindow_Scanning: '{0} of {1}',
  TAE_Vanilla_Restore_Animations: 'Restore {0}',
})

let view = 200
// What a view has is kept outside of its panels
beforeEach(() => void view++)

const shown: TimeActPanels = {
  scanned: 5,
  toScan: 5,
  hasBehaviors: false,
  hasAssets: true,
  canSaveDeflate: true,
  source: 11,
  sourceName: 'c0000',
  kind: 'Character',
  isWaiting: false,
  timeAct: 21,
  timeActName: 'a000',
  isReadable: true,
  nameMask: 'aXXX',
  warning: null,
  animation: 31,
  animationName: 'a000_003000',
  whyNotRegister: 'No behavior',
  copied: null,
  docs: [7],
  version: 1,
}

async function setup(
  of: Component<Record<string, never>>,
  change: Partial<TimeActPanels> = {},
  more: MockHandlers = {},
) {
  const lists = fakeLists({
    'tae/sources': [
      { id: 11, cells: ['c0000', 'Player', '*', ''] },
      { id: 12, cells: ['c3000', '', '', '2'] },
    ],
    'tae/time-acts': [
      { id: 21, cells: ['a000', 'Walking', '*', '3', '1'], vanilla: 'Modified' },
      { id: 22, cells: ['a001', '', '', '3', '0'] },
    ],
    'tae/animations': [
      { id: 31, cells: ['a000_003000', 'Attack', '', '3000', '3000'], vanilla: 'Modified' },
      { id: 32, cells: ['a000_003001', '', '*', '3001', '3001'] },
    ],
    'tae/found': [{ id: 41, cells: ['a000_003000  Attack'] }],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'tae/view/panels': () => ({ ...shown, ...change }),
    'settings/get': () => ({
      TimeActEditor_Source_List_Display_Aliases: true,
      TimeActEditor_TimeAct_List_Display_Aliases: true,
      TimeActEditor_Animation_List_Alias_Display: 1,
      TimeActEditor_Display_Vanilla_Markers: true,
    }),
    ...more,
  })
  const page = await render(Panel, { of, view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, row: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

const changes: Changes = { docs: [7], ids: 'All', reveal: null }
const refuse = (message: string) => () => {
  throw new ApiError({ code: 'Refused', message, details: null })
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name }).first()

test('what makes a list outdated', () => {
  const change = { kind: 'view-changed', project: 1, editor: 'tae', view: 0, change: 'Selection' } as const
  const outdated = listOutdated(1, () => 0)
  expect(outdated(change, [])).toBe('rows')
  expect(outdated({ ...change, view: 1 }, [])).toBeUndefined()
  // Another view can have opened a source
  expect(sourcesOutdated(1)({ ...change, view: 1 })).toBe('rows')
  expect(sourcesOutdated(1)({ ...change, project: 2 })).toBeUndefined()
})

test('source aliases share the model wrap setting and truncation takes priority', async () => {
  const settings = {
    TimeActEditor_Source_List_Display_Aliases: true,
    TimeActEditor_Source_List_Truncate_Aliases: false,
    Interface_Alias_Wordwrap_Model_Editor: true,
  }
  const { page, mock, sent } = await setup(
    SourceList,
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
  const name = page.getByText('Player', { exact: true })
  const cog = page.getByRole('button', { name: 'EDITOR_CogMenu_TT' })
  const wrap = screen.getByRole('menuitemcheckbox', { name: 'TAE_SourceWindow_Wrap_Aliases' })
  await expect.element(name).toHaveClass('wrap')
  await cog.click()
  await expect.element(wrap).toBeChecked()
  await wrap.click()
  await expect.element(name).toHaveClass('full')
  expect(sent('settings/set')).toEqual([{ values: { Interface_Alias_Wordwrap_Model_Editor: false } }])
  await screen.getByRole('menuitemcheckbox', { name: 'EDITOR_Alias_Truncate' }).click()
  await expect.element(name).toHaveClass('cut')
  await expect.element(wrap).toHaveAttribute('aria-disabled', 'true')
})

test('the sources by tab, while they are still being found', async () => {
  const { page, sent, row } = await setup(SourceList, { scanned: 2 })
  await expect.element(page.getByText('2 of 5')).toBeVisible()
  await expect.element(row('c0000\\*')).toHaveTextContent('c0000* Player')
  await expect.element(row('c3000')).toHaveTextContent('c3000 [2]')
  await page.getByRole('tab', { name: 'TAE_SourceWindow_Tab_Assets' }).click()
  await vi.waitFor(() =>
    expect(sent('list/open').at(-1)).toEqual({
      source: 'tae/sources',
      args: { view, kind: 'Asset', filter: '', exact: false },
    }),
  )
})

test('a link to an already open source shows its owning tabs once', async () => {
  const previous = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('tae')
  const tabs = vi.mocked(openPanel).mockClear()
  shell.selected = 1
  try {
    const { mock, sent } = await setup(
      SourceList,
      { focusRequest: 12 },
      {
        'tae/views': () => [
          { view: view - 1, active: false, shown: 'c3000' },
          { view, active: true, shown: 'c0000' },
        ],
      },
    )
    await vi.waitFor(() => expect(tabs).toHaveBeenCalledTimes(6))
    expect(tabs.mock.calls).toEqual([
      ['tae/sources', { view, focus: false }],
      ['tae/time-acts', { view, focus: false }],
      ['tae/graph', { view, focus: false }],
      ['tae/viewport', { view, focus: false }],
      ['tae/properties', { view, focus: false }],
      ['tae/animations', { view }],
    ])
    mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Selection' })
    await vi.waitFor(() => expect(sent('tae/view/panels').length).toBeGreaterThan(1))
    expect(sent('tae/views')).toHaveLength(1)
    expect(tabs).toHaveBeenCalledTimes(6)
  } finally {
    shell.selected = previous
    editor.mockRestore()
  }
})

test.each(['owner', 'project', 'editor'])('a later %s prevents an old source from taking focus', async (what) => {
  const previous = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('tae')
  const tabs = vi.mocked(openPanel).mockClear()
  shell.selected = 1
  let release!: () => void
  const pending = new Promise<void>((finish) => (release = finish))
  try {
    const { sent } = await setup(
      SourceList,
      { focusRequest: 12 },
      {
        'tae/views': async () => {
          await pending
          return [{ view: what === 'owner' ? view + 1 : view, active: true, shown: 'c0000' }]
        },
      },
    )
    await vi.waitFor(() => expect(sent('tae/views')).toHaveLength(1))
    if (what === 'project') shell.selected = 2
    if (what === 'editor') editor.mockReturnValue('model')
    release()
    await userEvent.tab()
    expect(tabs).not.toHaveBeenCalled()
  } finally {
    release()
    shell.selected = previous
    editor.mockRestore()
  }
})

test('a source is read once, and not again when that fails', async () => {
  const { mock, sent } = await setup(
    TimeActList,
    { isWaiting: true, timeAct: null },
    { 'tae/view/read': refuse('It is broken') },
  )
  await vi.waitFor(() => expect(sent('tae/view/read')).toEqual([{ view }]))
  mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Active' })
  await vi.waitFor(() => expect(sent('tae/view/panels').length).toBeGreaterThan(1))
  expect(sent('tae/view/read')).toHaveLength(1)
})

test('a new link can retry a failed read with the same source still visible', async () => {
  const state = { isWaiting: true, readRequest: 71 }
  const { mock, sent } = await setup(TimeActList, state, { 'tae/view/read': refuse('Missing time act') })
  await vi.waitFor(() => expect(sent('tae/view/read')).toHaveLength(1))
  mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Selection' })
  await vi.waitFor(() => expect(sent('tae/view/panels').length).toBeGreaterThan(1))
  expect(sent('tae/view/read')).toHaveLength(1)
  state.readRequest++
  mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Selection' })
  await vi.waitFor(() => expect(sent('tae/view/read')).toEqual([{ view }, { view }]))
})

test.each([true, false])('a new link during a read is checked again when still waiting is %s', async (waiting) => {
  const state = { isWaiting: true, readRequest: 81 }
  let release!: () => void
  const pending = new Promise<void>((resolve) => (release = resolve))
  try {
    const { mock, sent } = await setup(TimeActList, state, { 'tae/view/read': () => pending.then(() => null) })
    await vi.waitFor(() => expect(sent('tae/view/read')).toHaveLength(1))
    state.readRequest++
    mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Selection' })
    await vi.waitFor(() => expect(sent('tae/view/panels').length).toBeGreaterThan(1))
    await userEvent.tab()
    expect(sent('tae/view/read')).toHaveLength(1)
    const before = sent('tae/view/panels').length
    state.isWaiting = waiting
    release()
    await vi.waitFor(() => expect(sent('tae/view/panels').length).toBeGreaterThan(before))
    if (waiting) await vi.waitFor(() => expect(sent('tae/view/read')).toHaveLength(2))
    else {
      await userEvent.tab()
      expect(sent('tae/view/read')).toHaveLength(1)
    }
  } finally {
    release()
  }
})

test('the menu of a time act', async () => {
  const { row, sent } = await setup(TimeActList, {}, { 'tae/time-act/restore-animations': () => null })
  await row('a000').click({ button: 'right' })
  await expect.element(item('TAE_SelectionWindow_Context_Register')).toHaveAttribute('aria-disabled', 'true')
  await item('Restore 1').click()
  await vi.waitFor(() => expect(sent('tae/time-act/restore-animations')).toEqual([{ view, timeAct: 21 }]))
})

test('the time act of a behavior file stays the only one', async () => {
  const { row } = await setup(TimeActList, { kind: 'Behavior' })
  await row('a000').click({ button: 'right' })
  for (const name of ['Duplicate', 'Delete', 'Rename...', 'Import']) {
    await expect.element(item(`TAE_SelectionWindow_Context_${name}`)).toHaveAttribute('aria-disabled', 'true')
  }
})

test('a new name is checked while it is typed', async () => {
  const { row, sent } = await setup(
    TimeActList,
    {},
    {
      'tae/time-act/check-name': ({ name }: { name: string }) => (name === 'a001' ? 'It is taken' : null),
      'tae/time-act/rename': () => null,
    },
  )
  await row('a000').click({ button: 'right' })
  await item(/Context_Rename/).click()
  const dialog = screen.getByRole('dialog')
  const apply = dialog.getByRole('button', { name: 'TAE_SelectionWindow_Context_Rename' })
  await expect.element(dialog.getByRole('textbox')).toHaveValue('a000')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('textbox').fill('a001')
  await expect.element(dialog.getByText('It is taken')).toBeVisible()
  await dialog.getByRole('textbox').fill('a005')
  await apply.click()
  await vi.waitFor(() => expect(sent('tae/time-act/rename')).toEqual([{ view, timeAct: 21, name: 'a005' }]))
  await vi.waitFor(() => expect(screen.getByRole('dialog').query()).toBeNull())
})

test('an import asks whether to replace, and an export whether to overwrite', async () => {
  const { row, sent } = await setup(
    TimeActList,
    {},
    {
      'platform/pick-file': () => '/files/a001.tae',
      'platform/pick-folder': () => '/out',
      'settings/set': () => null,
      'tae/time-act/import': ({ existing }: { existing: string | null }) => (existing ? null : { replaces: 'a001' }),
      'tae/time-act/export': ({ overwrite }: { overwrite: boolean }) => {
        const folder = sent('settings/set').length
        if (!folder) return { kind: 'NoFolder' }
        return overwrite ? { kind: 'Done', count: 1 } : { kind: 'Exists', count: 1, path: '/out/a000.tae' }
      },
    },
  )
  await row('a000').click({ button: 'right' })
  await item('TAE_SelectionWindow_Context_Import').click()
  await expect.element(screen.getByText('a001 is there')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_No' }).click()
  const args = { view, timeAct: 21, path: '/files/a001.tae' }
  await vi.waitFor(() =>
    expect(sent('tae/time-act/import')).toEqual([
      { ...args, existing: null },
      { ...args, existing: 'Keep' },
    ]),
  )

  await row('a000').click({ button: 'right' })
  await item('TAE_SelectionWindow_Context_Export').click()
  await expect.element(screen.getByText('Overwrite /out/a000.tae?')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Yes' }).click()
  await vi.waitFor(() =>
    expect(sent('tae/time-act/export').map((one) => (one as { overwrite: boolean }).overwrite)).toEqual([
      false,
      false,
      true,
    ]),
  )
  expect(sent('settings/set')).toEqual([{ values: { TimeActEditor_Export_Directory: '/out' } }])
})

test('another ID for an animation', async () => {
  const { row, sent } = await setup(
    AnimationList,
    {},
    {
      'tae/animation/check-id': ({ text }: { text: string }) => ({
        current: '3000',
        refusal: text === '3001' ? 'It is in use' : null,
        name: `a000_00${text}`,
        isSame: text === '3000',
      }),
      'tae/animation/set': () => null,
    },
  )
  await row('a000_003000').click()
  await userEvent.keyboard('{F2}')
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByRole('textbox')).toHaveValue('3000')
  await dialog.getByRole('textbox').fill('3001')
  await expect.element(dialog.getByText('It is in use')).toBeVisible()
  await dialog.getByRole('textbox').fill('3005')
  await expect.element(dialog.getByText('Becomes a000_003005')).toBeVisible()
  await dialog.getByRole('button', { name: 'TAE_AnimationWindow_Change_ID_Confirm' }).click()
  await vi.waitFor(() =>
    expect(sent('tae/animation/set')).toEqual([{ view, animation: 31, field: 'Id', text: '3005' }]),
  )
})

test('the menus of an animation and of the space below', async () => {
  const { page, row, sent } = await setup(
    AnimationList,
    { copied: 'a001_005000' },
    { 'tae/animation/paste': () => null, 'tae/animation/create': () => changes },
  )
  await row('a000_003001').click({ button: 'right' })
  await expect.element(item(/Revert_Animation/)).toHaveAttribute('aria-disabled', 'true')
  await item(/^Paste a001_005000/).click()
  await vi.waitFor(() => expect(sent('tae/animation/paste')).toEqual([{ view, timeAct: 21 }]))
  await page.getByRole('listbox').click({ button: 'right', position: { x: 20, y: 300 } })
  expect(item('TAE_AnimationWindow_Context_Delete').query()).toBeNull()
  await item('TAE_AnimationWindow_Context_Create').click()
  await vi.waitFor(() => expect(sent('tae/animation/create')).toEqual([{ view, timeAct: 21, after: 31 }]))
})

test('an animation file is imported after both questions', async () => {
  const { row, sent } = await setup(
    AnimationList,
    {},
    {
      'platform/pick-file': () => '/files/new.hkx',
      'tae/animation/import': ({ confirmed }: { confirmed: string[] }) =>
        (['Replace', 'OtherTypes'] as const)[confirmed.length] ?? null,
    },
  )
  await row('a000_003000').click({ button: 'right' })
  await item('TAE_AnimationWindow_Context_Import_HKX').click()
  await expect.element(screen.getByText('Replace a000_003000?')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Yes' }).click()
  await expect.element(screen.getByText('Not for c0000')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Yes' }).click()
  await vi.waitFor(() =>
    expect(sent('tae/animation/import').at(-1)).toEqual({
      view,
      animation: 31,
      path: '/files/new.hkx',
      confirmed: ['Replace', 'OtherTypes'],
    }),
  )
})

test('the question before a save', async () => {
  const problems = { count: 2, fixable: 1, lines: ['not sorted', 'twice'] }
  const mock = mockBackend({ 'tae/save-check': () => problems, 'tae/save-check/fix': () => null })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name)
  const ask = async (button: RegExp) => {
    const answer = checkBeforeSave(projectApi(1), null)
    await expect.element(screen.getByText(/2 problems, 1 to fix\s+- not sorted\s+- twice/)).toBeVisible()
    await screen.getByRole('button', { name: button }).click()
    const may = await answer
    await vi.waitFor(() => expect(screen.getByRole('dialog').query()).toBeNull())
    return may
  }
  expect(await ask(/Box_Cancel/)).toBe(false)
  expect(await ask(/Box_No/)).toBe(true)
  expect(sent('tae/save-check/fix')).toHaveLength(0)
  expect(await ask(/Box_Yes/)).toBe(true)
  expect(sent('tae/save-check/fix')).toHaveLength(1)
  problems.count = 0
  expect(await checkBeforeSave(projectApi(1), 1)).toBe(true)
})

test('a search and its results', async () => {
  const found: FoundState = {
    scope: 'CurrentTimeAct',
    isRunning: false,
    isTruncated: false,
    isStale: false,
    isAboutEvents: false,
    count: 1,
    animations: 1,
    sources: 1,
    eventsInAnimations: 0,
    plan: null,
    applied: null,
  }
  const { page, sent } = await setup(
    SearchTool,
    {},
    {
      'tae/search': () => null,
      'tae/found/state': () => (sent('tae/search').length ? found : null),
      'tae/found/show': () => ({ view, time: null }),
    },
  )
  await page.getByRole('textbox', { name: 'TAE_SearchTool_Animation' }).fill('attack')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('1 results')).toBeVisible()
  const query = { animation: 'attack', event: '', field: '', value: '', value2: '', exact: false }
  expect(sent('tae/search')).toEqual([{ view, scope: 'CurrentTimeAct', query: { ...query, comparison: 'Contains' } }])
  await page.getByRole('button', { name: /a000_003000/ }).click()
  await vi.waitFor(() => expect(sent('tae/found/show')).toEqual([{ view, finder: 'Local', found: 41 }]))
})

test('the history leads back and forth', async () => {
  const step = (id: number) => ({ id, name: `Step ${id}`, details: null })
  const { page, sent } = await setup(
    History,
    {},
    {
      'edit/steps': () => ({ undo: [step(2), step(1)], redo: [step(3), step(4)], refused: null, version: 1 }),
      'edit/undo-to': () => changes,
      'edit/redo-to': () => changes,
    },
  )
  const steps = page.getByRole('button', { name: /^Step/ })
  await expect.element(steps.nth(1)).toHaveAttribute('aria-current', 'step')
  expect(steps.elements().map((one) => one.textContent.trim())).toEqual(['Step 1', 'Step 2', 'Step 3', 'Step 4'])
  await steps.first().click()
  await steps.nth(3).click()
  const history = { editor: 'tae', view }
  await vi.waitFor(() => expect(sent('edit/redo-to')).toEqual([{ ...history, step: 4 }]))
  expect(sent('edit/undo-to')).toEqual([{ ...history, step: 1 }])
})
