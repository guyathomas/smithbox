import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Clipboard } from '../../bindings/ed-map/actions'
import type { Problem } from '../../bindings/ed-map/check-search'
import type { ChosenMaps, MapContentsInfo, MapListFilter, MapListInfo } from '../../bindings/ed-map/page'
import type { MapItem, SaveError, Unloaded } from '../../bindings/ed-map/session'
import { openPanel, shell } from '$lib/shell'
import { EditorDock } from '$lib/shell/dock.svelte'
import { projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { look, setLook, setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Create from '../maptools/creation/Create.svelte'
import LightShell from '../maptools/light-shell/LightShell.svelte'
import Visibility from '../maptools/visibility/Visibility.svelte'
import Panel from './Panel.test.svelte'
import Contents from './ui/Contents.svelte'
import History from './ui/History.svelte'
import Maps from './ui/Maps.svelte'
import { checkBeforeSave } from './ui/save-check.svelte'
import SaveCheck from './ui/SaveCheck.svelte'
import './ui/panels'

setTexts({
  MAP_Creation_Type: 'Kind',
  MAP_Creation_Add: 'Add {0}',
  MAP_Visibility_Tag: 'Alias tag',
  MAP_Visibility_ShowTag: 'Show tagged',
  MAP_Visibility_HideTag: 'Hide tagged',
  MAP_Clipboard_Paste_Count: 'Paste ({0})',
  MAP_Clipboard_Paste_Here: 'Paste {0} Here',
  MAP_Contents_Search_No_Property: 'No property {0}',
  MAP_Contents_Visibility: 'Show or hide {0}',
  MAP_History_Tool_Step_Undo_TT: 'Undoes {0}',
  MAP_History_Tool_Step_Other_Maps_TT: '{0} not in {1}',
  MAP_History_Tool_Unload_Count: '{0} would remove {1}',
  MAP_List_Filter_Pattern: 'Pattern {0}',
  MAP_List_Filter_Remove: 'Remove {0}',
  MAP_List_Load_Maps: 'Load {0} maps',
  MAP_List_Loading_Batch: 'Loading {0}: {1} done',
  MAP_List_Match_Count: '{0} of {1}',
  MAP_List_Options: '{0}: options',
  MAP_List_Search: '{0}: search',
  MAP_SaveCheck_Summary: '{0} errors, {1} warnings, {2} maps',
  MAP_SaveException_Missing_Reference: '{0}, {1}, {2}',
  MAP_Target_Picker_Active_Map: 'Active: {0}',
})

const A = 'm10_00_00_00'
const B = 'm60_44_50_00'
const listInfo: MapListInfo = {
  shown: 2,
  total: 2,
  isNarrowed: false,
  badPatterns: [],
  special: null,
  progress: { done: 0, total: 0, loading: [], queued: [] },
  statusVersion: 1,
}
const contentsInfo: MapContentsInfo = {
  map: 9,
  name: A,
  alias: 'Castle',
  root: 90,
  creatable: [
    { kind: 'Part', class: 'Enemy', isThere: true },
    { kind: 'Part', class: 'Player', isThere: false },
  ],
  hasLightAtlases: false,
  needsVanilla: false,
  problems: [],
}
const chosen: ChosenMaps = {
  maps: [
    { name: A, alias: 'Castle', doc: 9, isLoading: false, isPinned: false },
    { name: B, alias: 'Field', doc: null, isLoading: false, isPinned: true },
    { name: 'm60_45_50_00', alias: '', doc: null, isLoading: false, isPinned: false },
  ],
  isLoading: false,
  droppedSteps: 0,
  pins: 1,
  related: [B],
  adjacent: [['m60_44_51_00'], [], [], [], [], [], [], []],
}
const clipboard: Clipboard = { count: 1, text: 'Ape', maps: [A], open: [9] }
const filter: MapListFilter = { id: 'one', name: 'Tiles', needsAll: false, patterns: ['^m60'] }
const maps = (saveError: SaveError | null = null): MapItem[] => [
  { name: A, alias: 'Castle', state: 'Open', view: 0, open: { doc: 9, root: 90, unsaved: [], saveError } },
  { name: B, alias: '', state: 'Closed', view: null, open: null },
]
const changes = { docs: [], ids: 'All' as const, reveal: null, version: 1 }
const nothing = () => null

vi.mock('$lib/shell', async (original) => ({
  ...(await original<typeof import('$lib/shell')>()),
  openPanel: vi.fn(),
}))

let project = 1300
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}, view = 0) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'map/list': [
      { id: 1, cells: [A, 'Castle', '', '1', '', 'open', '1', 'Castle'] },
      { id: 2, cells: [B, 'Field', '(Queued)', '', '', 'pinned', '1', 'Field'] },
    ],
    'map/contents': [
      { id: 90, cells: [A, 'Castle', 'map', 'MapRoot', '', '1', '', '', A], open: true },
      {
        id: 91,
        cells: ['Part', '', 'category', 'Part', '', '', '2', '1', 'Part'],
        heading: true,
        depth: 1,
        open: true,
      },
      { id: 92, cells: ['Enemy', '', 'type', 'Part', '', '', '2', '1', 'Enemy'], heading: true, depth: 2, open: true },
      { id: 20, cells: ['c1000_9000', 'Ape', 'object', 'Part', '', '', '', '', 'c1000_9000'], depth: 3 },
      { id: 21, cells: ['c1000_9001', '', 'object', 'Part', '1', '', '', '', 'c1000_9001'], depth: 3 },
      { id: 70, cells: ['m10_0000.btl', '', 'file', 'Light', '', '', '0', '0', 'm10_0000.btl'], depth: 2 },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'map/list/info': () => listInfo,
    'map/list/filters': () => [filter],
    'map/list/chosen': () => chosen,
    'map/list/load': nothing,
    'map/list/pin': nothing,
    'map/list/save-filter': () => 'new',
    'map/list/delete-filter': nothing,
    'map/maps': () => maps(),
    'map/views': () => [{ view: 0, isActive: true, map: A, objects: [20] }],
    'map/load-all': nothing,
    'map/contents/info': () => contentsInfo,
    'map/create/maps': () => [
      { target: { view: 0, instance: 18, map: 9, version: 2 }, name: A, active: true, parts: [], regions: [] },
    ],
    'map/create/targets': () => [
      { kind: 'Light', class: 'Light', parent: 70, file: 'm10_0000.btl' },
      { kind: 'Light', class: 'Light', parent: 71, file: 'm10_0001.btl' },
    ],
    'map/create/blank': () => 40,
    'map/contents/group': () => ({ objects: [20, 21], deletable: [21] }),
    'map/contents/fold': nothing,
    'map/contents/reveal': () => 21,
    'map/contents/set-visible': nothing,
    'map/selection': () => ({ objects: [20], hasLights: false, hasOrder: true }),
    'map/names/available': () => false,
    'map/selection/about': () => ({ count: 1, hasModel: true, hasLayer: false, partner: null }),
    'map/select': nothing,
    'map/light-files': () => [{ node: 70, name: 'm10_0000' }],
    'map/object/copied': () => clipboard,
    'map/object/copy': () => clipboard,
    'map/object/paste': () => changes,
    'map/object/create': () => changes,
    'map/object/duplicate': () => changes,
    'map/object/delete': () => changes,
    'map/object/move': () => changes,
    'map/object/reorder': () => changes,
    'map/object/broken-references': () => ({ references: [], question: null }),
    'map/field/clear-references': () => changes,
    'map/world/game': () => 'ER',
    'map/variant/supported': () => false,
    'map/entities/info': ({ objects }) =>
      objects.map((id) => ({
        id,
        kind: 'Part' as const,
        typeName: 'Enemy',
        role: 'Enemy' as const,
        name: `n${id}`,
        shownName: `n${id}`,
        alias: null,
        parent: 90,
      })),
    'settings/get': () => ({
      MapEditor_MapContentList_DisplayVisibilityIcon: true,
      MapEditor_Map_List_Enable_Load_on_Double_Click: true,
      MapEditor_SaveCheck_Enabled: true,
    }),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = ++project
  render(Panel, { of, project: id, view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { id, lists, mock, sent }
}
const menuItem = (name: string | RegExp) => screen.getByRole('menuitem', { name })
const openMenu = (row: string) => screen.getByText(row, { exact: true }).click({ button: 'right' })

// ---- The list of maps ----

test('Light Shell help follows the saved visibility choice even without a loaded map', async () => {
  const settings = { MapEditor_LightShell_Help_Seen: true }
  const { mock, sent } = await setup(LightShell, {
    'map/light-shell/page': () => ({ active: null, assets: false, needs_instance: false, loaded: [] }),
    'settings/get': () => ({ ...settings }),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
  })
  const help = screen.getByText('MAP_LightShell_Help', { exact: true })
  const toggle = screen.getByRole('button', { name: 'KIT_Toggle_Section' })
  await expect.element(help).toBeVisible()
  await toggle.click()
  await expect.element(help).not.toBeInTheDocument()
  await toggle.click()
  await expect.element(help).toBeVisible()
  expect(sent('settings/set')).toEqual([
    { values: { MapEditor_LightShell_Help_Seen: false } },
    { values: { MapEditor_LightShell_Help_Seen: true } },
  ])
})

test('map names and object aliases can wrap independently in the same tree', async ({ onTestFinished }) => {
  const previous = {
    Interface_Alias_Wordwrap_General: look.Interface_Alias_Wordwrap_General,
    Interface_Alias_Wordwrap_Map_Editor: look.Interface_Alias_Wordwrap_Map_Editor,
  }
  onTestFinished(() => setLook(previous))
  setLook({ Interface_Alias_Wordwrap_General: true, Interface_Alias_Wordwrap_Map_Editor: false })
  await setup(Contents)
  const map = screen.getByText('Castle', { exact: true })
  const enemy = screen.getByText('Ape', { exact: true })
  await expect.element(map).toHaveClass('full')
  await expect.element(enemy).toHaveClass('wrap')
  setLook({ Interface_Alias_Wordwrap_General: false, Interface_Alias_Wordwrap_Map_Editor: true })
  await expect.element(map).toHaveClass('wrap')
  await expect.element(enemy).toHaveClass('full')
})

test('maps show their state, and a double click loads one', async () => {
  const { sent } = await setup(Maps)
  await expect.element(screen.getByRole('option').first()).toHaveTextContent(`${A}* Castle`)
  await expect.element(screen.getByText('(Queued)')).toBeVisible()
  await screen.getByText(B).dblClick()
  await vi.waitFor(() => expect(sent('map/list/load')).toMatchObject([{ view: 0, row: 2 }]))
})

test('the menu of a map is about all that are chosen', async () => {
  const { sent } = await setup(Maps)
  await openMenu(B)
  await menuItem('Load 2 maps').click()
  await vi.waitFor(() => expect(sent('map/list/load')).toMatchObject([{ row: 2 }]))
  await openMenu(B)
  // Only the clicked one is pasted into, when it is open
  await expect.element(menuItem('MAP_List_Load_Related')).toBeVisible()
  expect(menuItem('Paste Ape Here').query()).toBeNull()
  await menuItem('MAP_List_Copy_Map_IDs').click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual([`${A}\n${B}\nm60_45_50_00`]))
  await openMenu(`${A}*`)
  await menuItem('Paste Ape Here').click()
  await vi.waitFor(() => expect(sent('map/object/paste')).toEqual([{ map: 9, at: null }]))
  await openMenu(B)
  await menuItem('MAP_List_Load_Adjacent').click()
  await expect.element(menuItem('MAP_List_Load_Adjacent_East')).toHaveAttribute('aria-disabled', 'true')
  await menuItem('MAP_List_Load_Adjacent_All').click()
  await vi.waitFor(() => expect(sent('map/load-all')).toEqual([{ view: 0, maps: ['m60_44_51_00'], preferred: null }]))
  await openMenu(B)
  await menuItem('MAP_List_Unpin').click()
  await vi.waitFor(() => expect(sent('map/list/pin')).toEqual([{ maps: [B], pinned: false }]))
})

test('unloading asks about what is not saved', async () => {
  const answers: unknown[] = []
  const unload = ({ answer }: { answer: unknown }): Unloaded => {
    answers.push(answer)
    return answer ? { kind: 'Done' } : { kind: 'Ask', title: 'Confirm', text: 'Not saved', unsaved: [A] }
  }
  await setup(Maps, { 'map/unload': unload })
  await openMenu(B)
  await menuItem('MAP_List_Unload_Map').click()
  await expect.element(screen.getByText('Not saved')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  expect(answers).toEqual([null])
  await openMenu(B)
  await menuItem('MAP_List_Unload_Map').click()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_No' }).click()
  await vi.waitFor(() => expect(answers).toEqual([null, null, 'Discard']))
})

test('the list says what it leaves out and what is loading', async () => {
  await setup(Maps, {
    'map/list/info': () => ({
      ...listInfo,
      isNarrowed: true,
      shown: 1,
      badPatterns: ['('],
      progress: { done: 1, total: 4, loading: [A], queued: [B] },
    }),
  })
  await expect.element(screen.getByText('1 of 2')).toBeVisible()
  await expect
    .element(screen.getByRole('progressbar', { name: 'Loading 4: 1 done' }))
    .toHaveAttribute('aria-valuenow', '25')
  await expect.element(screen.getByText('MAP_List_Filter_Bad_Patterns')).toBeVisible()
})

test('a filter is made in a dialog and then used', async () => {
  const { sent } = await setup(Maps)
  await screen.getByRole('button', { name: 'MAP_Window_Map_List: options' }).click()
  await menuItem('MAP_Options_ListFilter_MenuList_Header').click()
  await menuItem('MAP_Options_ListFilter_Action_Create').click()
  const apply = screen.getByRole('button', { name: 'MAP_Options_ListFilter_Action_Create' })
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('textbox', { name: 'MAP_List_Filter_Name' }).fill('Caves')
  await screen.getByRole('textbox', { name: 'Pattern 1' }).fill('(')
  await screen.getByRole('button', { name: 'MAP_List_Filter_Add' }).click()
  await expect.element(screen.getByText('MAP_List_Filter_Bad_Pattern')).toBeVisible()
  await screen.getByRole('textbox', { name: 'Pattern 2' }).fill('^m31')
  await screen.getByRole('button', { name: 'Remove 1' }).click()
  await apply.click()
  const saved = { id: null, name: 'Caves', needsAll: false, patterns: ['^m31'] }
  await vi.waitFor(() => expect(sent('map/list/save-filter')).toEqual([saved]))
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { filter: 'new' } }))
})

test('Nightreign has variations to leave out', async () => {
  const { sent } = await setup(Maps, { 'map/list/info': () => ({ ...listInfo, special: 'Variations' }) })
  await expect.element(screen.getByText(B)).toBeVisible()
  await screen.getByRole('button', { name: 'MAP_Window_Map_List: options' }).click()
  await menuItem('MAP_List_Variation_Filter').click()
  await screen.getByRole('menuitemcheckbox', { name: 'MAP_List_Variation_Crater' }).click()
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { hiddenVariations: [2] } }))
})

test('a save that failed because of a name can be repaired', async () => {
  const missing = { object: 20, fields: ['PartName'], name: 'gone' }
  let error: SaveError = { message: 'No', missing, attempt: null }
  const { id, mock, sent } = await setup(Maps, { 'map/maps': () => maps(error) })
  const saved = () => mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Active' })
  // Nobody asked for an automatic one
  await vi.waitFor(() => expect(sent('map/maps')).toHaveLength(1))
  error = { message: 'No', missing, attempt: 5 }
  saved()
  await expect.element(screen.getByText('n20, PartName, gone')).toBeVisible()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Yes' }).click()
  await vi.waitFor(() =>
    expect(sent('map/field/clear-references')).toEqual([{ fields: [{ object: 20, path: 'PartName' }] }]),
  )
  // Once for each save
  saved()
  await vi.waitFor(() => expect(sent('map/maps').length).toBeGreaterThan(2))
  expect(screen.getByText('n20, PartName, gone').query()).toBeNull()
})

// ---- The contents ----

test('a cross-editor jump opens the owner tabs and reveals the row once, through a filter', async () => {
  const view = 3
  const { mock, sent, id, lists } = await setup(Contents, {}, view)
  const old = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('map')
  const tabs = vi.mocked(openPanel).mockClear()
  try {
    shell.selected = id
    const search = screen.getByRole('textbox', { name: /search/ })
    await search.fill('unrelated')
    await vi.waitFor(() => expect(sent('map/contents/info').at(-1)).toMatchObject({ text: 'unrelated' }))
    const jump = { object: 21, request: 42 }
    mock.use({
      'map/selection': () => ({ objects: [21], hasLights: false, hasOrder: true, jump }),
      'map/contents/reveal': () => {
        // Opening a folded group puts the requested row well outside the previous window.
        const above = Array.from({ length: 500 }, (_, i) => ({
          id: 1000 + i,
          cells: [`other-${i}`, '', 'object', 'Part', '', '', '', '', 'other'],
          depth: 3,
        }))
        lists.rows['map/contents']!.splice(4, 0, ...above)
        mock.emit({ kind: 'view-changed', project: id, editor: 'map', view, change: 'Filter' })
        return jump.object
      },
    })
    const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'map', view, change: 'Selection' })
    changed()
    await vi.waitFor(() => expect(tabs).toHaveBeenCalledTimes(4))
    expect(tabs.mock.calls).toEqual([
      ['map/maps', { view, focus: false }],
      ['map/properties', { view, focus: false }],
      ['map/viewport', { view, focus: false }],
      ['map/contents', { view }],
    ])
    expect(sent('map/contents/reveal')).toEqual([{ ...jump, view, text: '', flat: false, exact: false }])
    await expect.element(search).toHaveValue('')
    await vi.waitFor(() => expect(sent('list/index')).toContainEqual(expect.objectContaining({ id: 21 })))
    await vi.waitFor(() => {
      const box = screen.getByText('c1000_9001').element().getBoundingClientRect()
      expect(box.top).toBeGreaterThan(0)
      expect(box.bottom).toBeLessThan(window.innerHeight)
    })
    const before = sent('map/selection').length
    changed()
    await vi.waitFor(() => expect(sent('map/selection').length).toBeGreaterThan(before))
    expect(tabs).toHaveBeenCalledTimes(4)
  } finally {
    editor.mockRestore()
    shell.selected = old
  }
})

test.each(['editor', 'project'])('a jump can arrive ahead of the %s switch', async (late) => {
  const { mock, sent, id } = await setup(Contents)
  const { selected, chosen } = shell
  const editor = vi.spyOn(shell, 'editor', 'get').mockImplementation(() => shell.chosen)
  const tabs = vi.mocked(openPanel).mockClear()
  try {
    shell.selected = late === 'project' ? id + 1 : id
    shell.chosen = late === 'editor' ? 'param' : 'map'
    await expect.element(screen.getByText('c1000_9000')).toBeVisible()
    const jump = { object: 21, request: 42 }
    const before = sent('map/selection').length
    mock.use({ 'map/selection': () => ({ objects: [21], hasLights: false, hasOrder: true, jump }) })
    mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Selection' })
    await vi.waitFor(() => expect(sent('map/selection').length).toBeGreaterThan(before))
    await userEvent.tab()
    expect(sent('map/contents/reveal')).toEqual([])
    expect(tabs).not.toHaveBeenCalled()

    // Navigate makes this editor current. No second selection event follows.
    shell.selected = id
    shell.chosen = 'map'
    await vi.waitFor(() => expect(tabs).toHaveBeenCalledTimes(4))
    expect(sent('map/contents/reveal')).toEqual([{ ...jump, view: 0, text: '', flat: false, exact: false }])
  } finally {
    editor.mockRestore()
    shell.selected = selected
    shell.chosen = chosen
  }
})

test('the same jump can arrive on Active and Selection while its reveal is pending', async () => {
  const { mock, sent, id } = await setup(Contents)
  const old = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('map')
  const tabs = vi.mocked(openPanel).mockClear()
  let resolve!: (value: number) => void
  const promise = new Promise<number>((done) => (resolve = done))
  try {
    shell.selected = id
    await expect.element(screen.getByText('c1000_9000')).toBeVisible()
    const jump = { object: 21, request: 42 }
    mock.use({
      'map/selection': () => ({ objects: [21], hasLights: false, hasOrder: true, jump }),
      'map/contents/reveal': () => promise,
    })
    const changed = (change: 'Active' | 'Selection') =>
      mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change })
    changed('Active')
    await vi.waitFor(() => expect(sent('map/contents/reveal')).toHaveLength(1))
    const before = sent('map/selection').length
    changed('Selection')
    resolve(jump.object)
    await vi.waitFor(() => expect(sent('map/selection').length).toBeGreaterThan(before))
    await vi.waitFor(() => expect(tabs).toHaveBeenCalledTimes(4))
    expect(sent('map/contents/reveal')).toHaveLength(1)
  } finally {
    editor.mockRestore()
    shell.selected = old
  }
})

const interruptions = ['selection', 'project', 'editor', 'tab', 'closure']
test.each(interruptions)('a later %s supersedes a slow object jump', async (what) => {
  const { mock, sent, id } = await setup(Contents)
  const old = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('map')
  const dock = new EditorDock('map', projectApi(id))
  dock.views = [0, 1].map((view) => ({ slot: view, view, text: '' }))
  dock.ready = true
  const visible = vi.spyOn(shell, 'dock', 'get').mockReturnValue(dock)
  const tabs = vi.mocked(openPanel).mockClear()
  let resolve!: (value: number) => void
  const promise = new Promise<number>((done) => (resolve = done))
  try {
    shell.selected = id
    await expect.element(screen.getByText('c1000_9000')).toBeVisible()
    const jump = { object: 21, request: 42 }
    const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'map', view: 0, change: 'Selection' })
    mock.use({
      'map/selection': () => ({ objects: [21], hasLights: false, hasOrder: true, jump }),
      'map/contents/reveal': () => promise,
    })
    changed()
    await vi.waitFor(() => expect(sent('map/contents/reveal')).toHaveLength(1))
    if (what === 'selection') {
      mock.use({ 'map/selection': () => ({ objects: [20], hasLights: false, hasOrder: true }) })
      changed()
    } else if (what === 'project') shell.selected = id + 1
    else if (what === 'tab') dock.slot = 1
    else if (what === 'closure') dock.views.shift()
    else editor.mockReturnValue('model')
    resolve(21)
    await userEvent.tab()
    expect(tabs).not.toHaveBeenCalled()
  } finally {
    visible.mockRestore()
    editor.mockRestore()
    shell.selected = old
  }
})

test('the menu of an object has what can be done with the selection', async () => {
  const { sent } = await setup(Contents)
  await openMenu('c1000_9000')
  await menuItem(/^MAP_Actions_Duplicate( |$)/).click()
  await vi.waitFor(() =>
    expect(sent('map/object/duplicate')).toEqual([{ objects: [20], map: null, node: null, group: false }]),
  )
  await openMenu('c1000_9000')
  await menuItem(/^Paste \(Ape\)/).click()
  await vi.waitFor(() => expect(sent('map/object/paste')).toEqual([{ map: 9, at: null }]))
  await openMenu('c1000_9000')
  await menuItem(/^MAP_Actions_Reorder_Top/).click()
  await vi.waitFor(() => expect(sent('map/object/reorder')).toEqual([{ objects: [20], direction: 'top' }]))
})

test('deleting asks what happens to the references', async () => {
  const { sent } = await setup(Contents, {
    'map/object/broken-references': () => ({ references: [], question: '2 will break' }),
  })
  const remove = async () => {
    await openMenu('c1000_9000')
    await menuItem(/^MAP_Actions_Delete/).click()
    await expect.element(screen.getByText('2 will break')).toBeVisible()
  }
  await remove()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await remove()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_No' }).click()
  await vi.waitFor(() => expect(sent('map/object/delete')).toEqual([{ objects: [20], clearReferences: false }]))
})

test('groups are selected, deleted and added to', async () => {
  const { sent } = await setup(Contents)
  await openMenu('Enemy')
  await menuItem('MAP_Contents_Select_All').click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [20, 21], mode: 'Replace' }]))
  await openMenu('Enemy')
  await menuItem('MAP_Contents_Delete_All').click()
  await vi.waitFor(() => expect(sent('map/object/delete')).toEqual([{ objects: [21], clearReferences: false }]))
  // A category offers the types that aren't there yet
  await openMenu('Part')
  await menuItem('MAP_Contents_Create').click()
  expect(menuItem('Enemy').query()).toBeNull()
  await menuItem('Player').click()
  await vi.waitFor(() =>
    expect(sent('map/object/create')).toEqual([{ map: 9, kind: 'Part', class: 'Player', fields: [], at: null }]),
  )
})

test('a file row creates its light under that exact parent', async () => {
  const { sent } = await setup(Contents)
  await vi.waitFor(() => expect(sent('map/create/targets')).toHaveLength(1))
  await openMenu('m10_0000.btl')
  await menuItem('MAP_Contents_Create').click()
  await vi.waitFor(() =>
    expect(sent('map/create/blank')).toEqual([
      {
        target: { view: 0, instance: 18, map: 9, version: 2 },
        destination: { kind: 'Light', class: 'Light', parent: 70, file: 'm10_0000.btl' },
      },
    ]),
  )
})

test('create restores the category in C# precedence and keeps file-specific choices local', async () => {
  const { sent } = await setup(Create, {
    'settings/get': () => ({ Toolbar_Create_Light: true, Toolbar_Create_Region: true }),
    'map/create/targets': () => [
      { kind: 'Part', class: 'Enemy', parent: null, file: null },
      { kind: 'Event', class: 'Treasure', parent: null, file: null },
      { kind: 'Region', class: 'Sound', parent: null, file: null },
      { kind: 'Light', class: 'Light', parent: 70, file: 'm10_0000.btl' },
      { kind: 'FogVolume', class: 'Volume', parent: 71, file: 'm10.fvb' },
    ],
  })
  const select = (value: string) => screen.getByRole('combobox', { name: 'Kind: ' + value })
  await expect.element(screen.getByRole('button', { name: 'Add Light' })).toBeVisible()
  await select('Light').click()
  await screen.getByRole('option', { name: 'FogVolume' }).click()
  await expect.element(screen.getByRole('button', { name: 'Add Volume' })).toBeVisible()
  expect(sent('settings/set')).toHaveLength(0)
  await select('FogVolume').click()
  await screen.getByRole('option', { name: 'Event' }).click()
  await expect.element(screen.getByRole('button', { name: 'Add Treasure' })).toBeVisible()
  expect(sent('settings/set')).toEqual([
    {
      values: {
        Toolbar_Create_Part: false,
        Toolbar_Create_Region: false,
        Toolbar_Create_Event: true,
        Toolbar_Create_Light: false,
      },
    },
  ])
})

test('tag visibility restores its target and remembers the submitted tag and direction', async () => {
  const { sent } = await setup(Visibility, {
    'settings/get': () => ({ Toolbar_Tag_Visibility_Target: 'LOD', Toolbar_Tag_Visibility_State_Disabled: true }),
    'map/visibility/page': () => ({
      focused: [],
      dummy: false,
      edition: false,
      session: false,
      selected: 1,
      hidden: 0,
      total: 5,
    }),
    'map/visibility/editor': () => 1,
  })
  const field = screen.getByRole('textbox', { name: 'Alias tag' })
  await expect.element(field).toHaveValue('LOD')
  await field.fill(' water ')
  await screen.getByRole('button', { name: 'Show tagged' }).click()
  await vi.waitFor(() =>
    expect(sent('map/visibility/editor')).toEqual([{ view: 0, action: { Tag: { tag: 'water', visible: true } } }]),
  )
  await screen.getByRole('button', { name: 'Hide tagged' }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([
      { values: { Toolbar_Tag_Visibility_Target: 'water' } },
      { values: { Toolbar_Tag_Visibility_State_Enabled: true, Toolbar_Tag_Visibility_State_Disabled: false } },
      { values: { Toolbar_Tag_Visibility_State_Enabled: false, Toolbar_Tag_Visibility_State_Disabled: true } },
    ]),
  )
})

test('objects are hidden by their eyes, and the tree can be flat', async () => {
  const { sent } = await setup(Contents, {
    'map/contents/info': () => ({ ...contentsInfo, problems: [{ NoProperty: 'Nope' }] }),
  })
  await expect.element(screen.getByText('No property Nope')).toBeVisible()
  await screen.getByRole('button', { name: 'Show or hide c1000_9000' }).click()
  await screen.getByRole('button', { name: 'Show or hide c1000_9001' }).click({ modifiers: ['Shift'] })
  await vi.waitFor(() =>
    expect(sent('map/contents/set-visible')).toEqual([
      { view: 0, object: 20, sameType: false, visible: false },
      { view: 0, object: 21, sameType: true, visible: true },
    ]),
  )
  await screen.getByRole('button', { name: 'MAP_Window_Map_Contents: options' }).click()
  await menuItem('MAP_Contents_Contents_List').click()
  await screen.getByRole('menuitemcheckbox', { name: 'MAP_Options_ContentDisplay_Action_Flat' }).click()
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { flat: true } }))
})

test('lights need a file of the other map', async () => {
  const { sent } = await setup(Contents, {
    'map/selection': () => ({ objects: [20], hasLights: true, hasOrder: false }),
  })
  await openMenu('c1000_9000')
  await menuItem(/^MAP_Actions_Move_To_Map/).click()
  const apply = screen.getByRole('button', { name: 'MAP_Actions_Move_To_Map', exact: true })
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('combobox', { name: /^MAP_Target_Picker_Map/ }).click()
  await screen.getByRole('option', { name: `${A}: Castle` }).click()
  await screen.getByRole('combobox', { name: /^MAP_Target_Picker_Lights/ }).click()
  await screen.getByRole('option', { name: 'm10_0000' }).click()
  await apply.click()
  await vi.waitFor(() =>
    expect(sent('map/object/move')).toEqual([{ objects: [20], map: 9, node: 70, clearReferences: false }]),
  )
})

// ---- The history and the check ----

test('the history shows the steps of one map', async () => {
  const step = (id: number, name: string) => ({ id, name, details: null })
  await setup(History, {
    'edit/steps': () => ({
      version: 1,
      refused: null,
      undo: [step(3, 'Third'), step(2, 'Second'), step(1, 'First')],
      redo: [],
    }),
    'map/history/maps': () => [
      { step: 1, maps: [A] },
      { step: 2, maps: [B] },
      { step: 3, maps: [A, B] },
    ],
  })
  await expect.element(screen.getByText('3. Third')).toBeVisible()
  await expect.element(screen.getByText(`${A}, ${B}`)).toBeVisible()
  await screen.getByRole('combobox', { name: /^MAP_History_Tool_Map_Header/ }).click()
  await screen.getByRole('option', { name: A }).click()
  await expect.element(screen.getByText(`${A} would remove 2`)).toBeVisible()
  expect(screen.getByText('2. Second').query()).toBeNull()
  await userEvent.hover(screen.getByText('1. First'))
  await expect.element(screen.getByText(/Undoes 3\s+1 not in/)).toBeVisible()
})

test('the save check stops a save and repairs a reference', async () => {
  const problem: Problem = {
    map: A,
    object: 20,
    kind: 'BrokenReference',
    severity: 'Error',
    path: 'PartName',
    message: 'Bad',
  }
  const { id, sent } = await setup(SaveCheck, {
    'map/to-save': () => [A],
    'map/check': () => ({ problems: [problem, { ...problem, severity: 'Warning', path: null }], stopsSave: true }),
    'map/save': () => ({ saved: [A], failed: [], warnings: [] }),
  })
  expect(await checkBeforeSave(projectApi(id), 0, false)).toBe(false)
  await expect.element(screen.getByText('1 errors, 1 warnings, 1 maps')).toBeVisible()
  await screen.getByRole('button', { name: 'MAP_SaveCheck_Clear', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('map/field/clear-references')).toEqual([{ fields: [{ object: 20, path: 'PartName' }] }]),
  )
  await screen.getByRole('button', { name: 'n20' }).first().click()
  await vi.waitFor(() => expect(sent('map/select')).toEqual([{ view: 0, objects: [20], mode: 'Replace' }]))
  await screen.getByRole('button', { name: 'MAP_SaveCheck_Save_Anyway' }).click()
  await vi.waitFor(() => expect(sent('map/save')).toEqual([{ maps: [A] }]))
})
