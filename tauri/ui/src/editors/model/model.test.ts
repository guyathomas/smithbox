import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Page as CollisionPage } from '../../bindings/ed-model/collision'
import type { Page as EdgePage } from '../../bindings/ed-model/edge'
import type { ModelViewState } from '../../bindings/ed-model/model_edits'
import type { ViewedFile } from '../../bindings/ed-model/ui_lists'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps } from '$lib/props/testing'
import { openPanel, shell } from '$lib/shell'
import { loadKeybinds } from '$lib/shell/shortcuts.svelte'
import { openTools } from '$lib/shell/state.svelte'
import type { PropertiesInfo } from '../../bindings/ed-model/ui_props'
import Panel from './Panel.test.svelte'
import Collision from './collision/Collision.svelte'
import Edge from './edge/Edge.svelte'
import Contents from './ui/Contents.svelte'
import DisplayRotation from './ui/DisplayRotation.svelte'
import Files from './ui/Files.svelte'
import Models from './ui/Models.svelte'
import Properties from './ui/Properties.svelte'
import { sharedOf } from './ui/shared.svelte'
import './ui/panels'
import './edge/panels'

vi.mock('$lib/shell', async (original) => ({
  ...(await original<typeof import('$lib/shell')>()),
  openPanel: vi.fn(),
}))

setTexts({
  MAP_EdgeEditor_Mode_Select: 'Select and Move',
  MAP_EdgeEditor_Field_End: 'End',
  MAP_Ledges_SelectPoint: 'Pick {0}',
  MAP_Ledges_Point: 'Move shared point',
  MODEL_Contents_Drop_Dummy_Attach: 'Attach to {0}',
  MODEL_Contents_Drop_Dummy_Parent: 'Move to {0}',
  MODEL_Contents_Visibility: 'Show or hide {0}',
  MODEL_List_Options: '{0}: options',
  MODEL_List_Search: '{0}: search',
  MODEL_SourceList_Indexing_Edge: 'EDGE {0} of {1}',
  MODEL_Properties_Mixed_Types: 'Several types: {0}',
  MODEL_Properties_Edge_Collision_Space: 'In the space of {0}',
  MODEL_Properties_Material_Preview_Shader: 'Shader: {0}',
  MODEL_Properties_Material_Preview_Not_Found: 'No {0}',
  MODEL_Properties_Material_Preview_Log_Texture_Exported: 'Exported to {0}',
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
  rootSelected: false,
  canPull: false,
  parked: [],
  version: 1,
  docs: [9],
}
const info = {
  name: 'c1000',
  path: '/chr/c1000.chrbnd.dcx',
  hasCollision: false,
  hasChanges: true,
  needsVanilla: false,
}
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
      { id: 20, cells: ['Master', 'Node', '', ''], depth: 2, open: true, vanilla: 'Modified' },
      { id: 21, cells: ['Hand', 'Node', '1', ''], depth: 3 },
      { id: UNDER_BONE + 30, cells: ['Master [100]', 'Dummy', '', ''], depth: 3 },
      { id: 22, cells: ['Skin', 'Material', '', ''], depth: 2 },
    ],
  })
  // The one that is shown
  lists.selected.add(0)
  const mock = mockBackend({
    ...lists.handlers,
    ...fakeProps({
      20: [
        {
          path: 'Name',
          label: 'Bone name',
          help: 'What it is called',
          widget: { kind: 'Text', multiline: false },
          value: ['Hand'],
          decorations: [{ kind: 'Custom', name: 'model/type', data: { type: 'string', shown: true } }],
        },
      ],
    }).handlers,
    'model/view/file': () => viewed,
    'model/view/state': () => state,
    'model/contents/info': () => info,
    'model/dummies/state': () => ({ count: 2, matching: 0, selected: 1, selectedIds: [100] }),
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
  return { page, sent, changed, id, lists, mock }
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

test('a refresh while a model link starts does not cancel its task, but a newer request can replace it', async () => {
  const asked = { view: 0, file: 5, load: { kind: 'named' as const, name: 'o100', orFirst: true }, request: 14 }
  let now: ViewedFile = { ...viewed, asked }
  let release!: () => void
  const held = new Promise<void>((resolve) => (release = resolve))
  const { sent, changed, page } = await setup(Files, {
    'model/view/file': () => now,
    'model/view/choose': async ({ request }) => {
      if (request === asked.request) await held
      return null
    },
  })
  try {
    await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([asked]))
    now = { ...now, asked: { ...asked }, file: { id: 5, name: 'o100', path: '/asset/o100', list: 'assets' } }
    changed()
    await expect
      .element(page.getByRole('tab', { name: 'MODEL_SourceList_Tab_Assets' }))
      .toHaveAttribute('aria-selected', 'true')
    expect(sent('model/view/choose')).toEqual([asked])
    const again = { ...asked, request: 15 }
    now = { ...now, asked: again }
    changed()
    await vi.waitFor(() => expect(sent('model/view/choose')).toEqual([asked, again]))
  } finally {
    release()
  }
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

test('the eye honors a remapped Apply to All chord only while held', async () => {
  let bound = true
  const { page, sent } = await setup(Contents, {
    'model/contents/set-visible': nothing,
    'settings/keybinds': () => ({
      keys: bound
        ? [
            {
              id: 'Apply_to_All',
              category: 'Contextual',
              categoryTitle: '',
              title: '',
              help: '',
              hidden: false,
              defaults: [],
              bindings: [
                { code: 'KeyJ', key: 92, alt: true, ctrl: false, shift: false, text: 'Alt+J' },
                { code: 'Space', key: 51, alt: false, ctrl: false, shift: false, text: 'Space' },
              ],
            },
          ]
        : [],
      mouse: [],
    }),
  })
  await loadKeybinds()
  const eye = page.getByRole('button', { name: 'Show or hide Hand' })
  const press = (type: string, target: Element = document.body) =>
    target.dispatchEvent(new KeyboardEvent(type, { code: 'KeyJ', key: 'j', altKey: true, bubbles: true }))
  const click = () => eye.click({ modifiers: ['Alt'] })
  try {
    await expect.element(eye).toBeVisible()
    press('keydown')
    await click()
    await eye.click()
    press('keyup')
    await click()
    press('keydown')
    window.dispatchEvent(new Event('blur'))
    await click()
    press('keydown', page.getByRole('textbox').first().element())
    await click()
    const requests = sent('model/contents/set-visible')
    expect(requests).toMatchObject([true, false, false, false, false].map((sameKind) => ({ object: 21, sameKind })))
    expect(sent('list/select')).toEqual([])

    // The tree also handles Space itself and stops the keydown from bubbling.
    const tree = page.getByRole('tree').element()
    const space = (type: string) =>
      tree.dispatchEvent(new KeyboardEvent(type, { code: 'Space', key: ' ', bubbles: true }))
    space('keydown')
    await eye.click()
    space('keyup')
    await eye.click()
    expect(sent('model/contents/set-visible').slice(-2)).toMatchObject([{ sameKind: true }, { sameKind: false }])
  } finally {
    bound = false
    await loadKeybinds()
  }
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

test('a linked object is visible after its filtered branch opens beyond the row window', async () => {
  const { page, id, lists, mock, sent, changed } = await setup(Contents)
  const previous = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('model')
  const tabs = vi.mocked(openPanel).mockClear()
  try {
    shell.selected = id
    const search = page.getByRole('textbox')
    await search.fill('Skin')
    await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { text: 'Skin' } }))
    const above = Array.from({ length: 500 }, (_, i) => ({
      id: 1000 + i,
      cells: [`other-${i}`, 'Node', '', ''],
      depth: 3,
    }))
    lists.rows['model/contents']!.splice(3, 0, ...above)
    const link = { ...info, jump: { object: 21, request: 12 } }
    mock.use({
      'model/contents/info': () => link,
      'model/view/state': () => ({ ...state, selection: [21] }),
    })
    changed()
    await vi.waitFor(() => expect(tabs).toHaveBeenLastCalledWith('model/contents', { view: 0 }))
    await expect.element(search).toHaveValue('')
    await vi.waitFor(() => expect(sent('list/index')).toContainEqual(expect.objectContaining({ id: 21 })))
    await vi.waitFor(() => {
      const box = page.getByText('Hand', { exact: true }).element().getBoundingClientRect()
      expect(box.top).toBeGreaterThan(0)
      expect(box.bottom).toBeLessThan(window.innerHeight)
    })
    changed()
    await vi.waitFor(() => expect(sent('model/contents/info').length).toBeGreaterThan(3))
    expect(tabs).toHaveBeenCalledTimes(5)
  } finally {
    editor.mockRestore()
    shell.selected = previous
  }
})

test('a model object link superseded by a click never steals focus', async () => {
  const { page, id, mock, changed, sent } = await setup(Contents)
  const previous = shell.selected
  const editor = vi.spyOn(shell, 'editor', 'get').mockReturnValue('model')
  const tabs = vi.mocked(openPanel).mockClear()
  try {
    shell.selected = id
    await expect.element(page.getByText('Hand', { exact: true })).toBeVisible()
    let reads = 0
    mock.use({ 'model/contents/info': () => (reads++ === 0 ? { ...info, jump: { object: 21, request: 12 } } : info) })
    changed()
    await vi.waitFor(() => expect(reads).toBe(2))
    expect(tabs).not.toHaveBeenCalled()
    expect(sent('list/index')).toEqual([])
  } finally {
    editor.mockRestore()
    shell.selected = previous
  }
})

test("what differs from the game's model is asked for once and coloured", async () => {
  const { page, sent, changed } = await setup(Contents, {
    'model/contents/info': () => ({ ...info, needsVanilla: true }),
    'model/vanilla/read': () => new Promise<boolean>(() => {}),
  })
  await vi.waitFor(() => expect(sent('model/vanilla/read')).toEqual([{ view: 0 }]))
  changed()
  await vi.waitFor(() => expect(sent('model/contents/info')).toHaveLength(2))
  expect(sent('model/vanilla/read')).toHaveLength(1)
  await expect.element(page.getByText('Master', { exact: true })).toHaveAttribute('data-vanilla', 'Modified')
})

test('the Contents node menu reorders and adds objects', async () => {
  const { page, sent } = await setup(Contents, {
    'model/object/add-dummy': () => changes,
    'model/object/add-bone': () => changes,
    'model/object/move': () => changes,
  })
  const row = (name: RegExp) => page.getByRole('treeitem').filter({ hasText: name })
  await row(/Hand/).click({ button: 'right' })
  await item(/^MODEL_Tools_Action_Reorder_Top/).click()
  await vi.waitFor(() => expect(sent('model/object/move')).toEqual([{ view: 0, objects: null, to: 'top' }]))
  await row(/Hand/).click({ button: 'right' })
  await item('MODEL_Tools_Action_Add_Title').click()
  await item('MODEL_Tools_Action_Add_Dummy').click()
  await vi.waitFor(() => expect(sent('model/object/add-dummy')).toEqual([{ view: 0, point: null }]))

  await row(/Hand/).click({ button: 'right' })
  await item('MODEL_Tools_Action_Add_Title').click()
  await item('MODEL_Tools_Action_Add_Bone').click()
  await vi.waitFor(() => expect(sent('model/object/add-bone')).toEqual([{ view: 0 }]))
})

test('the Contents root menu adds materials and asks before reloading a modified model', async () => {
  const { page, sent } = await setup(Contents, {
    'model/object/add-material': () => changes,
    'model/view/reload': nothing,
  })
  const root = page.getByRole('treeitem').filter({ hasText: /c1000\*/ })
  await root.click({ button: 'right' })
  await item('MODEL_Tools_Action_Add_Title').click()
  await item('MODEL_Tools_Action_Add_Material').click()
  await vi.waitFor(() => expect(sent('model/object/add-material')).toEqual([{ view: 0 }]))

  await root.click({ button: 'right' })
  await item('MODEL_Root_Reload').click()
  expect(sent('model/view/reload')).toHaveLength(0)
  await screen.getByRole('button', { name: 'MODEL_Root_Reload_Confirm_Yes' }).click()
  await vi.waitFor(() => expect(sent('model/view/reload')).toEqual([{ view: 0 }]))
})

test('contents frame, pull and refresh only the viewport of their view', async () => {
  const { page, sent, id } = await setup(Contents, {
    'model/viewport/frame': nothing,
    'model/viewport/pull': () => changes,
    'settings/get': () => ({ ModelEditor_Viewport_Live_Preview: false }),
  })
  const refresh = vi.fn()
  const { viewports } = sharedOf(id)
  viewports[1] = { id: 6, refresh: vi.fn() }
  viewports[0] = { id: 7, refresh }
  const row = page.getByRole('treeitem').filter({ hasText: 'Hand' })
  await row.click({ button: 'right' })
  await item('MODEL_Tools_Action_Frame_Context_Title').click()
  await vi.waitFor(() => expect(sent('model/viewport/frame')).toEqual([{ viewport: 7, selection: true }]))
  await row.click({ button: 'right' })
  await item('MODEL_Tools_Action_Pull_Title').click()
  await vi.waitFor(() => expect(sent('model/viewport/pull')).toEqual([7]))
  await vi.waitFor(() => expect(refresh).toHaveBeenCalledTimes(1))
  await page.getByRole('button', { name: 'MODEL_Contents_Header: options' }).click()
  await item('MODEL_Contents_Refresh_Viewport').click()
  expect(refresh).toHaveBeenCalledTimes(2)
  delete viewports[0]
  await row.click({ button: 'right' })
  await expect.element(item('MODEL_Tools_Action_Pull_Title')).toBeDisabled()
})

test('a new material selection cannot be pulled even while a bone is still selected in the view', async () => {
  const { page, id } = await setup(Contents, {
    'model/view/state': () => ({ ...state, selection: [21], canPull: true }),
  })
  sharedOf(id).viewports[0] = { id: 7, refresh: vi.fn() }
  await page.getByRole('treeitem').filter({ hasText: 'Skin' }).click({ button: 'right' })
  await expect.element(item('MODEL_Tools_Action_Pull_Title')).toBeDisabled()
  await expect.element(item('MODEL_Tools_Action_Frame_Context_Title')).toBeEnabled()
})

test('activating a contents row frames the object or the entire model at its root', async () => {
  const { page, sent, id } = await setup(Contents, { 'model/viewport/frame': nothing })
  const { viewports } = sharedOf(id)
  viewports[1] = { id: 6, refresh: vi.fn() }
  viewports[0] = { id: 7, refresh: vi.fn() }
  const row = (name: RegExp) => page.getByRole('treeitem').filter({ hasText: name })
  await row(/Hand/).dblClick()
  await row(/c1000\*/).dblClick()
  await vi.waitFor(() =>
    expect(sent('model/viewport/frame')).toEqual([
      { viewport: 7, selection: true },
      { viewport: 7, selection: false },
    ]),
  )
  delete viewports[0]
  await row(/Hand/).dblClick()
  expect(sent('model/viewport/frame')).toHaveLength(2)
})

test('the model root can fork the parent asset even when its FLVER has a different name', async () => {
  const { page, sent } = await setup(Contents, {
    'model/contents/info': () => ({ ...info, path: '/asset/aeg/aeg001/AEG001_020.geombnd.dcx' }),
    'map/variant/supported': () => true,
  })
  await vi.waitFor(() => expect(sent('map/variant/supported')).toHaveLength(1))
  await page
    .getByRole('treeitem')
    .filter({ hasText: /c1000\*/ })
    .click({ button: 'right' })
  await expect.element(item('MAP_AssetVariant_Context')).toBeVisible()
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
  await row('Master [100]').dropTo(row('Hand'))
  await item('Move to Hand').click()
  await vi.waitFor(() => expect(sent('model/object/reparent').at(-1)).toEqual({ view: 0, object: 30, bone: 21 }))
})

test('collision waits for the Material page before switching to Create and reading meshes', async () => {
  const collision: CollisionPage = {
    id: shown.model,
    version: 7,
    display: { layer: 'Low', mode: 'Off', materials: false, hidden: [], create: false },
    changed: false,
    selected: null,
    preview: null,
    meshes: null,
    layers: [
      {
        layer: 'Low',
        name: 'aeg001_003_l',
        path: null,
        dirty: false,
        exists: true,
        error: null,
        bodies: 1,
        triangles: 50,
        vertices: 40,
        painted: 0,
        moved: 0,
        counts: [],
        choices: [
          {
            name: null,
            shape: null,
            motion: null,
            template: false,
            current: 'CompressedMesh',
            kinds: ['CompressedMesh'],
            dynamic: false,
          },
        ],
      },
    ],
  }
  let release!: () => void
  const hold = new Promise<void>((resolve) => (release = resolve))
  let refreshing = false
  const { page, sent } = await setup(Collision, {
    'settings/keybinds': () => ({ keys: [], mouse: [] }),
    'havok/collision/surfaces': () => [],
    'model/collision/hide': nothing,
    'model/collision/hover': nothing,
    'model/collision/page': async () => {
      if (collision.display.materials) {
        refreshing = true
        await hold
      }
      return collision
    },
    'model/collision/action': ({ action, version }) => {
      if (version !== collision.version) throw new Error('Stale collision version')
      if (action.kind === 'Display') collision.display = action.display
      if (action.kind === 'Source') collision.meshes = [{ material: 'Stone', triangles: 2, parsed: null }]
      collision.version += 2
      return { faces: 0, template: null }
    },
  })
  const tab = (name: string) => page.getByRole('tab', { name: 'MAP_CollisionEditor_Tab_' + name })
  try {
    await tab('Material').click()
    await vi.waitFor(() => expect(refreshing).toBe(true))
    expect(page.container.querySelector('[role="tablist"]')?.closest('[inert]')).toBeTruthy()
  } finally {
    release()
  }
  await tab('Create').click()
  await expect.element(page.getByRole('button', { name: 'MODEL_CollisionTool_Create_Build' })).toBeEnabled()
  expect(sent('model/collision/action').slice(0, 3)).toMatchObject([
    { version: 7, action: { kind: 'Display', display: { materials: true, create: false } } },
    { version: 9, action: { kind: 'Display', display: { materials: false, create: true } } },
    { version: 11, action: { kind: 'Source' } },
  ])
})

test('display rotation changes individual axes and turntable settings on this view', async () => {
  const { page, sent } = await setup(DisplayRotation, {
    'model/viewport/turntable': () => ({ angles: [0, 0, 0], spin: false, speed: 30 }),
    'model/viewport/set-turntable': nothing,
  })
  await page.getByRole('textbox', { name: 'Y', exact: true }).fill('-27.5')
  await page.getByRole('button', { name: 'MODEL_DisplayRotation_Quick_Z' }).click()
  await page.getByRole('checkbox', { name: 'MODEL_DisplayRotation_Spin' }).click()
  await page.getByRole('textbox', { name: 'MODEL_DisplayRotation_Speed' }).fill('-48')
  await page.getByRole('button', { name: 'MODEL_DisplayRotation_Reset' }).click()
  await vi.waitFor(() =>
    expect(sent('model/viewport/set-turntable')).toEqual([
      { view: 0, change: { kind: 'axis', axis: 1, degrees: -27.5 } },
      { view: 0, change: { kind: 'quick', axis: 2 } },
      { view: 0, change: { kind: 'spin', on: true } },
      { view: 0, change: { kind: 'speed', speed: -48 } },
      { view: 0, change: { kind: 'reset' } },
    ]),
  )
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

const properties: PropertiesInfo = {
  objects: [20],
  typeName: 'Node',
  mixed: [],
  collision: null,
  edge: null,
  material: null,
  file: '/chr/c1000.chrbnd.dcx',
  search: '',
  exact: false,
  docs: [9],
}

test('the properties of a bone', async () => {
  const { page, sent } = await setup(Properties, {
    'model/properties/info': () => properties,
    'model/properties/search': nothing,
  })
  await expect.element(page.getByRole('textbox', { name: 'Bone name' })).toHaveValue('Hand')
  await expect.element(page.getByText('string', { exact: true })).toBeVisible()
  await expect.element(page.getByText('MODEL_Properties_Col_Object_Type Node')).toBeVisible()

  await page.getByText('Bone name', { exact: true }).click({ button: 'right' })
  await item('MODEL_PropertyView_Context_Action_Copy_Type').click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['string']))

  await page.getByRole('textbox', { name: 'MODEL_Window_Properties: search' }).fill('val:3')
  await vi.waitFor(() => expect(sent('model/properties/search')).toEqual([{ view: 0, text: 'val:3', exact: false }]))

  await page.getByRole('button', { name: 'MODEL_Window_Properties: options' }).click()
  await item('MODEL_Properties_List_Menu').hover()
  await screen.getByRole('menuitemcheckbox', { name: 'MODEL_Properties_Toggle_Type_Col' }).click()
  await vi.waitFor(() => expect(sent('settings/set')).toHaveLength(1))
})

test('why there is nothing to edit', async () => {
  let now: PropertiesInfo = { ...properties, objects: [], typeName: null, mixed: ['Node', 'Mesh'] }
  const { page, changed } = await setup(Properties, { 'model/properties/info': () => now })
  await expect.element(page.getByText('Several types: Node, Mesh')).toBeVisible()
  now = { ...now, mixed: [], collision: { name: 'o100', binder: null } }
  changed()
  await expect.element(page.getByText('MODEL_Properties_Collision_Read_Only')).toBeVisible()
  now = { ...now, collision: null }
  changed()
  await expect.element(page.getByText('MODEL_Properties_No_Selection')).toBeVisible()
})

test('picking an edge point waits for the mode change and its fresh selection stamp', async () => {
  const color = { X: 1, Y: 2, Z: 3 }
  const edge: EdgePage = {
    stamp: { view: 0, id: shown.model, revision: 1, sequence: 1 },
    name: 'o000100',
    file: 'o000100.edge',
    id: 1,
    collision: null,
    editable: true,
    created: false,
    mode: 'DrawHang',
    drawing: false,
    first: false,
    entries: [
      {
        kind: 'Hang',
        a: [0, 0, 0],
        b: [4, 0, 0],
        pull: [0, 0, 0],
        pull_flag: 0,
        group: 0,
        variation: 0,
        unknown: 0,
      },
    ],
    selected: 0,
    picked: null,
    wire: null,
    params: false,
    issues: [],
    message: null,
  }
  let finish!: () => void
  let refresh!: () => void
  const { page, sent } = await setup(Edge, {
    'settings/get': () => ({
      Viewport_Edge_Point_Size: 1,
      Viewport_Edge_Segment_Radius: 1,
      Viewport_Edge_Grapple_Color: color,
      Viewport_Edge_Pull_Color: color,
      Viewport_Edge_Hang_Color: color,
      Viewport_Edge_Hug_Color: color,
      Viewport_Edge_Selected_Color: color,
      Viewport_Edge_Hover_Color: color,
    }),
    'model/edge/hover': nothing,
    'model/edge/hide': nothing,
    'model/edge/page': async () => {
      if (edge.mode === 'Select' && !edge.picked) await new Promise<void>((resolve) => (refresh = resolve))
      return edge
    },
    'model/edge/action': async ({ action }) => {
      if (action.kind === 'Mode') {
        await new Promise<void>((resolve) => (finish = resolve))
        edge.mode = action.mode
        edge.stamp.sequence++
      } else if (action.kind === 'Select') edge.picked = ['End', 2, 1]
      return edge
    },
  })
  const pick = page.getByRole('button', { name: 'Pick End', exact: true })
  await page.getByRole('button', { name: 'Select and Move', exact: true }).click()
  await vi.waitFor(() => expect(finish).toBeDefined())
  await expect.element(pick).toBeDisabled()
  finish()
  await vi.waitFor(() => expect(refresh).toBeDefined())
  await expect.element(pick).toBeDisabled()
  refresh()
  await expect.element(pick).toBeEnabled()
  await pick.click()
  await expect.element(page.getByRole('textbox', { name: 'Move shared point Y' })).toBeVisible()
  expect(sent('model/edge/action').at(-1)).toEqual({
    stamp: { view: 0, id: shown.model, revision: 1, sequence: 2 },
    action: { kind: 'Select', index: 0, point: 2 },
  })
})

test('the eye on a read-only EDGE property frames the displayed revision before revealing its markers', async () => {
  const entry = { view: 0, id: 31, revision: 6, object: 20, index: 2 }
  const edge = { collision: 'h001000', placements: ['m1 / h1'], placement: 0 }
  const row = {
    path: 'Edges[2]',
    label: 'Edges: 2',
    widget: { kind: 'Group' as const },
    readOnly: true,
    value: ['Edge'],
    decorations: [{ kind: 'Custom' as const, name: 'model/frame-edge', data: entry }],
  }
  let accept = () => {}
  const { page, sent } = await setup(Properties, {
    ...fakeProps({ 20: [row] }).handlers,
    'model/properties/info': () => ({ ...properties, edge }),
    'model/edge/frame-entry': () => new Promise<null>((resolve) => (accept = () => resolve(null))),
  })
  await page.getByRole('button', { name: 'MODEL_Properties_Edge_Select_Entry_TT' }).click()
  await vi.waitFor(() => expect(sent('model/edge/frame-entry')).toEqual([entry]))
  expect(sent('settings/set')).toEqual([])
  accept()
  await vi.waitFor(() => expect(sent('settings/set')).toEqual([{ values: { ModelEditor_DisplayEdgePoints: true } }]))
  await vi.waitFor(() => expect(openTools.get('model')).toBe('model/edge'))
  openTools.delete('model')
})

test('the EDGE file of a map is shown at another map piece', async () => {
  const edge = { collision: 'h001000', placements: ['m1 / h1', 'm2 / h1'], placement: 0 }
  const { page, sent } = await setup(Properties, {
    'model/properties/info': () => ({ ...properties, edge }),
    'model/edge/place': nothing,
  })
  await expect.element(page.getByText('In the space of h001000')).toBeVisible()
  await page.getByRole('combobox', { name: /MODEL_Properties_Edge_Placed_By/ }).click()
  await screen.getByRole('option', { name: 'm2 / h1' }).click()
  await vi.waitFor(() => expect(sent('model/edge/place')).toEqual([{ view: 0, placement: 1 }]))
})

test('the material that a model names', async () => {
  const path = 'N:\\Cloth.mtd'
  const material = {
    name: 'Cloth.mtd',
    source: 'MTD' as const,
    shader: 'C.spx',
    note: 'Soft',
    params: [['g_Color', '1, 0, 0']] as [string, string][],
    textures: [['g_Diffuse', 'N:\\cloth_a.tif']] as [string, string][],
  }
  const { page, sent } = await setup(Properties, {
    'model/properties/info': () => ({ ...properties, material: path }),
    'material/preview': () => ({ material: material, docs: [3] }),
    'material/textures/export': ({ overwrite }: { overwrite: boolean }) => ({
      file: '/output/cloth_a.dds',
      exists: overwrite ? null : 'It is there already',
    }),
  })
  await expect.element(page.getByText('Shader: C.spx')).toBeVisible()
  await expect.element(page.getByRole('cell', { name: '1, 0, 0' })).toBeVisible()
  await page.getByRole('button', { name: 'MODEL_Properties_Material_Preview_Export_Texture_TT' }).click()
  await expect.element(screen.getByText('It is there already')).toBeVisible()
  await screen.getByRole('button', { name: 'TEXVIEW_Export_Overwrite' }).click()
  await expect.element(page.getByText('Exported to /output/cloth_a.dds')).toBeVisible()
  const request = { name: 'N:\\cloth_a.tif', model: '/chr/c1000.chrbnd.dcx' }
  expect(sent('material/textures/export')).toEqual([
    { ...request, overwrite: false },
    { ...request, overwrite: true },
  ])
})

test('without the Material Editor there is no preview', async () => {
  const { page, sent } = await setup(Properties, {
    'model/properties/info': () => ({ ...properties, material: 'N:\\Cloth.mtd' }),
    'material/preview': () => {
      throw new ApiError({ code: 'NotLoaded', message: 'Not loaded', details: null })
    },
  })
  await vi.waitFor(() => expect(sent('material/preview')).toHaveLength(1))
  await expect.element(page.getByText('MODEL_Properties_Material_Preview_Header')).not.toBeVisible()
})

test('a dummy leads to those with its reference ID', async () => {
  const { page, sent } = await setup(Contents, {
    'model/dummies/state': () => ({ count: 3, matching: 0, selected: 3, selectedIds: [100, 101] }),
    'model/dummies/select': nothing,
    'model/contents/reveal': nothing,
  })
  await page.getByRole('treeitem', { name: /Master \[100\]/ }).click({ button: 'right' })
  await item('MODEL_Dummy_Context_Select_Same').click()
  await vi.waitFor(() => expect(sent('model/dummies/select')).toEqual([{ view: 0, ids: '100, 101' }]))
  await page.getByRole('treeitem', { name: /Hand/ }).click({ button: 'right' })
  await expect.element(item('MODEL_Tools_Action_Delete_Title')).toBeVisible()
  await expect.element(item('MODEL_Dummy_Context_Change')).not.toBeInTheDocument()
})
