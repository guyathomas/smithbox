import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { TimelineBar } from '../../bindings/contract'
import type {
  CutActors,
  CutPlacement,
  CutsceneCamera,
  CutsceneOverview,
  CutscenePanel,
  CutsceneTimeline,
} from '../../bindings/ed-cutscene/ui'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps } from '$lib/props/testing'
import Panel from './Panel.test.svelte'
import Actors from './tools/Actors.svelte'
import Filters from './tools/Filters.svelte'
import './tools/panels'
import Placement from './tools/Placement.svelte'
import List from './ui/List.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'
import Timeline from './ui/Timeline.svelte'

setTexts({
  CUTSCENE_Actor_Remove_TT: 'Remove {0}',
  CUTSCENE_ActorsTool_Actor_Name: 'Named {0}',
  CUTSCENE_Camera_Clip_Summary: '{0}, {1} frames, {2}',
  CUTSCENE_Clip_Label: '{0} ({1} s)',
  CUTSCENE_Clip_Too_Long: '{0} but {1}',
  CUTSCENE_File_Paste_TT: 'Paste {0}',
  CUTSCENE_Keys_Count: '{0} keys',
  CUTSCENE_Keys_Key: 'Key {0}',
  CUTSCENE_Place_Now: '{0} at {1}, {2}, {3}',
  CUTSCENE_Properties_Placements: '{0} placements',
  CUTSCENE_Timeline_Add_Root: 'At {0}',
  CUTSCENE_Timeline_Add_Under: 'Under {0} at {1}',
  CUTSCENE_Timeline_Camera_Fov: '{0} {1}°',
  CUTSCENE_Timeline_Frame: '{0} of {1}',
})

const cut = { id: 20, place: 0, name: 'cut0010', frames: 6, framerate: 30, next: 30, first: 20 }
const panel: CutscenePanel = {
  cutscene: {
    doc: 7,
    id: 7,
    name: 's10_00_0010',
    needsRead: false,
    isRead: true,
    isUnsaved: false,
    error: null,
    map: 'm10_00_00_00',
    impliedMap: 'm10_00_00_00',
  },
  cut,
  search: { text: '', exact: false },
  propertySearch: { text: '', exact: false },
  count: 2,
  beside: 7,
  event: null,
  placement: null,
  copiedFile: null,
  copiedCut: null,
  docs: [7],
  version: 1,
}
const timeline: CutsceneTimeline = {
  cut: 20,
  frames: 6,
  framerate: 30,
  rows: [
    { id: 't1', label: 'a1000', depth: 0, empty: 'scrub' },
    { id: 't2', label: 'camera', depth: 1, empty: 'scrub' },
  ],
  timelines: [
    { id: 101, place: 0 },
    { id: 102, place: 1 },
  ],
  bars: [],
  events: [],
  event: null,
  timeline: null,
  cameras: [
    { camera: 40, name: 'first', spans: [[0, 3]], fovs: [30, 31, 32, 33, 34, 35] },
    { camera: 41, name: 'second', spans: [[3, 6]], fovs: [50, 50, 50, 50, 50, 50] },
  ],
  docs: [7],
  version: 1,
}

const bar: Omit<TimelineBar, 'id'> = {
  row: 0,
  start: 0,
  end: 6,
  label: '',
  color: 'red',
  selected: false,
  primary: false,
  edit: { move: true, start: false, end: true },
  locked: false,
  dull: false,
  hatched: false,
}

let project = 900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({
    'cutscene/files': [
      { id: 7, cells: ['s10_00_0010', 'The start', '*', '', '1'] },
      { id: 8, cells: ['s10_00_0020', '', '', '1', ''] },
    ],
    'cutscene/cuts': [
      { id: 20, cells: ['cut0010', '6', '0.2'] },
      { id: 30, cells: ['cut0020', '22', '0.7'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'cutscene/view': () => panel,
    'cutscene/timeline': () => timeline,
    'cutscene/maps': () => ['m10_00_00_00', 'm11_00_00_00'],
    'cutscene/files/menu': () => ({
      renameRefusal: 'It is of the game',
      deleteRefusal: null,
      deleteHelp: 'Gone',
      cutDeleteRefusal: null,
    }),
    'cutscene/files/status-version': () => 1,
    'cutscene/view/select-cut': () => null,
    'settings/get': () => ({ CutsceneEditor_List_Display_Aliases: true, CutsceneEditor_Playback_Speed: 1 }),
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () =>
    mock.emit({ kind: 'view-changed', project: id, editor: 'cutscene', view: 0, change: 'Selection' })
  return { page, mock, sent, changed, project: id }
}
const nothing = () => null
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('the cutscenes, the cuts and the map', async () => {
  const { page, sent } = await setup(List, { 'cutscene/view/map': nothing, 'cutscene/files/copy': nothing })
  await expect.element(page.getByRole('option', { name: /s10_00_0010/ })).toHaveTextContent('s10_00_0010* The start')
  await expect.element(page.getByRole('option', { name: /cut0020/ })).toHaveTextContent('cut0020(22 f, 0.7 s)')
  await page.getByRole('combobox', { name: /CUTSCENE_List_Map/ }).click()
  await screen.getByRole('option', { name: 'CUTSCENE_List_Map_None' }).click()
  expect(sent('cutscene/view/map')).toEqual([{ view: 0, map: null }])

  await page.getByRole('option', { name: /s10_00_0010/ }).click({ button: 'right' })
  await expect.element(item(/CUTSCENE_File_Rename/)).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item(/CUTSCENE_File_Paste/)).toHaveAttribute('aria-disabled', 'true')
  await item(/^CUTSCENE_File_Copy .*C$|^CUTSCENE_File_Copy$/).click()
  await vi.waitFor(() => expect(sent('cutscene/files/copy')).toEqual([{ view: 0, cutscene: 7 }]))
})

test('a copied cutscene is pasted, not the selected one', async () => {
  const { page, sent } = await setup(List, {
    'cutscene/view': () => ({ ...panel, copiedFile: { cutscene: 8, name: 's10_00_0020' } }),
    'cutscene/name/suggest': () => ({ about: 'A copy', name: 's10_00_0030' }),
    'cutscene/name/check': ({ name }) => ({ refusal: name === 'x' ? 'No name' : null, isSame: false, hint: null }),
    'cutscene/name/apply': nothing,
  })
  await page.getByRole('option', { name: /s10_00_0010/ }).click({ button: 'right' })
  await item(/CUTSCENE_File_Paste/).click()
  const box = screen.getByRole('dialog')
  const name = box.getByRole('textbox')
  await expect.element(name).toHaveValue('s10_00_0030')
  await name.fill('x')
  await expect.element(box.getByText('No name')).toBeVisible()
  await name.fill('s10_00_0040')
  await expect.element(box.getByText('No name')).not.toBeInTheDocument()
  await box
    .getByRole('button', { name: /Create|Paste|Apply|OK/i })
    .last()
    .click()
  await vi.waitFor(() =>
    expect(sent('cutscene/name/apply')).toMatchObject([{ naming: 'PasteFile', cutscene: 8, name: 's10_00_0040' }]),
  )
})

test('the length of a cut', async () => {
  const { page, sent } = await setup(List, {
    'cutscene/length/preview': () => ({
      extended: 3,
      trimmed: 0,
      removed: 1,
      listed: ['Subtitle 4'],
      keysDropped: 0,
      cameraKeysDropped: 0,
      folders: 1,
    }),
    'cutscene/length/change': nothing,
  })
  await page.getByRole('option', { name: /cut0010/ }).click({ button: 'right' })
  await item(/CUTSCENE_Length_Change/).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByRole('button', { name: 'CUTSCENE_Length_Apply' })).toBeDisabled()
  await box.getByRole('textbox', { name: 'CUTSCENE_Length_Frames' }).fill('4')
  await userEvent.keyboard('{Tab}')
  await expect.element(box.getByText('Subtitle 4')).toBeVisible()
  await box.getByRole('radio', { name: 'CUTSCENE_Length_Mode_Stretch' }).click()
  await box.getByRole('button', { name: 'CUTSCENE_Length_Apply' }).click()
  await expect.element(box).not.toBeInTheDocument()
  expect(sent('cutscene/length/change')).toEqual([{ view: 0, cutscene: 7, cut: 20, frames: 4, mode: 'Stretch' }])
})

test('the clock goes on with the next cut', async () => {
  let shown = panel
  let graph = timeline
  const settings = { CutsceneEditor_Continue_To_Next_Cut: true, CutsceneEditor_Loop: false }
  const { page, sent, changed } = await setup(Timeline, {
    'cutscene/view': () => shown,
    'cutscene/timeline': () => graph,
    'settings/get': () => ({ ...settings, CutsceneEditor_Playback_Speed: 1 }),
  })
  await expect.element(page.getByText('0 of 5')).toBeVisible()
  await expect.element(page.getByText('first 30°')).toBeVisible()
  await page.getByRole('button', { name: 'CUTSCENE_Timeline_Step_Forward_TT' }).click()
  await page.getByRole('button', { name: 'CUTSCENE_Timeline_Step_Forward_TT' }).click()
  await page.getByRole('button', { name: 'CUTSCENE_Timeline_Step_Forward_TT' }).click()
  await expect.element(page.getByText('second 50°')).toBeVisible()
  await page.getByRole('button', { name: 'CUTSCENE_Timeline_Play' }).click()
  await vi.waitFor(() => expect(sent('cutscene/view/select-cut')).toEqual([{ view: 0, cut: 30 }]))
  // The last one, where it stops
  shown = { ...panel, cut: { ...cut, id: 30, next: null } }
  graph = { ...timeline, cut: 30 }
  changed()
  await expect.element(page.getByText('5 of 5')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'CUTSCENE_Timeline_Play' })).toBeVisible()
  expect(sent('cutscene/view/select-cut')).toHaveLength(1)
})

test('events are added, copied and deleted', async () => {
  const graph: CutsceneTimeline = {
    ...timeline,
    bars: [{ ...bar, id: 200, row: 1, end: 5, label: 'first' }],
    events: [{ id: 200, number: 4, name: 'first', canCopy: false }],
    event: 200,
    timeline: { id: 102, place: 1 },
  }
  let isRead = false
  const { page, sent, changed } = await setup(Timeline, {
    'cutscene/view': () => ({ ...panel, event: 200 }),
    'cutscene/timeline': () => graph,
    'cutscene/timeline/pick': nothing,
    'cutscene/templates': () => ({
      isRead,
      templates: isRead
        ? [
            { kind: 5, name: 'Subtitle', help: 'Like s1' },
            { kind: 6, name: 'Fade', help: '' },
          ]
        : [],
    }),
    'cutscene/templates/read': () => ((isRead = true), null),
    'cutscene/events/add': nothing,
    'cutscene/events/duplicate': nothing,
    'cutscene/events/delete': nothing,
  })
  await page.getByRole('button', { name: 'CUTSCENE_Timeline_Add_Event', exact: true }).click()
  await vi.waitFor(() => expect(sent('cutscene/templates/read')).toHaveLength(1))
  changed()
  await expect.element(screen.getByText('Under 1 at 0')).toBeVisible()
  await screen.getByRole('option', { name: 'Fade' }).click()
  expect(sent('cutscene/events/add')).toEqual([{ view: 0, kind: 6, frame: 0, under: 102 }])

  const area = page.getByRole('application')
  await area.click({ button: 'right', position: { x: 500, y: 34 + 21 } })
  await expect.element(item(/New_Resource/)).toHaveAttribute('aria-disabled', 'true')
  await item(/CUTSCENE_Timeline_Delete/).click()
  await vi.waitFor(() => expect(sent('cutscene/events/delete')).toEqual([{ view: 0, event: 200 }]))
})

const overview: CutsceneOverview = {
  problems: ['It has no player'],
  cameras: [{ name: 'first', event: 200, frames: [0, 6], fov: 30.366, near: 0.1, far: 10000 }],
  cameraCount: 1,
  actors: [{ name: 'c0000_0000', event: 201, model: 'c0000', bones: 2 }],
  actorCount: 1,
  placements: [
    { animation: 60, name: 'a1000', position: [1.5, 0, -2], canMove: true, isUnplaced: false, atOrigin: false },
    { animation: 61, name: 'a2000', position: [0, 0, 0], canMove: false, isUnplaced: true, atOrigin: true },
  ],
  placementCount: 2,
  docs: [7],
  version: 1,
}

test('what the cut was built from', async () => {
  const { page, sent } = await setup(Properties, {
    'cutscene/overview': () => overview,
    'cutscene/view/select-event': nothing,
    'cutscene/view/select-placement': nothing,
    'cutscene/placement/add-offsets': nothing,
  })
  await expect.element(page.getByText('It has no player')).toBeVisible()
  await expect.element(page.getByText('f0-6 · fov 30.4° · near 0.1 far 10000')).toBeVisible()
  await page.getByRole('button', { name: 'c0000_0000' }).click()
  expect(sent('cutscene/view/select-event')).toEqual([{ view: 0, event: 201 }])
  await expect.element(page.getByText('a1000: (1.5, 0, -2)')).toBeVisible()
  await page.getByRole('button', { name: 'CUTSCENE_Properties_Move' }).click()
  expect(sent('cutscene/view/select-placement')).toEqual([{ view: 0, animation: 60 }])
  await page.getByRole('button', { name: 'CUTSCENE_Offset_Add' }).click()
  expect(sent('cutscene/placement/add-offsets')).toEqual([{ view: 0 }])
})

const camera: CutsceneCamera = {
  camera: 40,
  name: 'first',
  clip: { isSpline: true, frames: 6 },
  mode: 'Keyed',
  format: 'Auto',
  keys: [
    { frame: 0, position: [0, 0, 0], rotation: [0, 0, 0], fov: 30, curve: 'Smooth' },
    { frame: 4, position: [1, 2, 3], rotation: [0, 90, 0], fov: 45, curve: 'Hold' },
  ],
  key: 4,
  lacksVanilla: false,
  docs: [7],
  version: 1,
}

test('the keys of a camera', async () => {
  const props = fakeProps({
    40: [{ path: '4/Fov', label: 'Fov', widget: { kind: 'Number', step: 0.1 }, value: ['45'] }],
    200: [{ path: 'Start', label: 'Start', widget: { kind: 'Number', step: 1 }, value: ['0'] }],
  } as never)
  const { page, sent } = await setup(Properties, {
    ...props.handlers,
    'cutscene/view': () => ({ ...panel, event: 200 }),
    'cutscene/camera': () => camera,
    'cutscene/camera/clips': () => [{ file: 'a.json', name: 'Fly', map: null, duration: 1 }],
    'cutscene/camera/clips/apply': () => 'Applied',
    'cutscene/camera/mode': nothing,
    'cutscene/camera/keys/add': nothing,
    'cutscene/camera/keys/delete': nothing,
    'cutscene/view/select-key': nothing,
  })
  await expect.element(page.getByText('CUTSCENE_Camera_Format_Spline, 6 frames, 30')).toBeVisible()
  await expect.element(page.getByRole('textbox', { name: /Fov/ })).toHaveValue('45')
  // A click puts the playhead there, and the next key is added at it
  await page.getByRole('button', { name: '4', exact: true }).click()
  expect(sent('cutscene/view/select-key')).toEqual([{ view: 0, frame: 4 }])
  await page.getByRole('button', { name: 'CUTSCENE_Keys_Add' }).click()
  expect(sent('cutscene/camera/keys/add')).toEqual([{ view: 0, camera: 40, frame: 4 }])
  await page.getByRole('button', { name: 'CUTSCENE_Keys_Delete' }).click()
  expect(sent('cutscene/camera/keys/delete')).toEqual([{ view: 0, camera: 40, frame: 4 }])

  await page.getByRole('combobox', { name: /CUTSCENE_Clip_Clip/ }).click()
  await screen.getByRole('option', { name: 'Fly (1.0 s)' }).click()
  await expect.element(page.getByText('30 but 5')).toBeVisible()
  await page.getByRole('button', { name: 'CUTSCENE_Clip_Start_Playhead' }).click()
  await page.getByRole('button', { name: 'CUTSCENE_Clip_Apply' }).click()
  await expect.element(page.getByText('Applied', { exact: true })).toBeVisible()
  expect(sent('cutscene/camera/clips/apply')).toEqual([
    { view: 0, camera: 40, file: 'a.json', startFrame: 4, fit: false, keyStep: 0 },
  ])
})

const placement: CutPlacement = {
  cut: 20,
  player: { name: 'c0000_0000', position: [1, 2, 3], facing: 90, frame: 2 },
  canMove: true,
  hasFixed: false,
  placement: 60,
  docs: [7],
  version: 1,
}
const objects = {
  places: [
    { name: 'Gate', kind: 'Region', position: [5, 6, 7], facing: 45 },
    { name: 'c2130_9000', kind: 'Enemy', position: [8, 8, 8], facing: 10 },
    { name: 'c2140_9000', kind: 'DummyEnemy', position: [9, 9, 9], facing: 20 },
  ],
  enemies: [
    { place: 1, model: 'c2130', isHuman: false, charaInit: -1, npcParam: 1 },
    { place: 2, model: 'c2140', isHuman: false, charaInit: -1, npcParam: 2 },
  ],
}

test('the cut is moved to a place of the map', async () => {
  let shown = placement
  const { page, sent, changed } = await setup(Placement, {
    'cutscene/placement': () => shown,
    'cutscene/map/objects': () => objects as never,
    'cutscene/placement/move': nothing,
  })
  const x = page.getByRole('textbox', { name: 'CUTSCENE_Place_Position X' })
  await expect.element(x).toHaveValue('1')
  await expect.element(page.getByText('c0000_0000 at (1, 2, 3), 90, 2')).toBeVisible()
  await page.getByRole('combobox', { name: /CUTSCENE_Place_From_Map/ }).click()
  await screen.getByRole('option', { name: 'Gate (Region)' }).click()
  await expect.element(x).toHaveValue('5')
  await page.getByRole('button', { name: 'CUTSCENE_Place_Apply' }).click()
  expect(sent('cutscene/placement/move')).toEqual([{ view: 0, cut: 20, position: [5, 6, 7], facing: 45 }])
  // Something else moved it
  shown = { ...placement, player: { ...placement.player!, position: [4, 2, 3] } }
  changed()
  await expect.element(x).toHaveValue('4')
})

const actors: CutActors = {
  cut: 20,
  actors: [
    { actor: 50, name: 'c0000_0000', model: 'c0000', looks: { kind: 'equip', value: 2 } },
    { actor: 51, name: 'c2130_9000', model: 'c2130', looks: { kind: 'part', name: 'c2130_9000', charaInit: null } },
  ],
  canAdd: true,
  hasEquip: true,
  position: [1, 0, 1],
  facing: 180,
  map: 'm10_00_00_00',
  isMapOpen: false,
  usedParts: ['c2130_9000'],
  docs: [7],
  version: 1,
}

test('an actor for a character of the map', async () => {
  const { page, sent } = await setup(Actors, {
    'cutscene/actors': () => actors,
    'cutscene/map/objects': () => objects as never,
    'cutscene/characters': () => [{ id: 'c2140', alias: 'Omen' }],
    'cutscene/character/read': () => ['a000_000001', 'a000_000000'],
    'cutscene/actors/name': ({ source }) => ({
      name: source.kind === 'part' ? source.name : 'c2140_0000',
      refusal: null,
    }),
    'cutscene/actors/add': () => 'c2140_9000',
    'cutscene/actors/remove': nothing,
    'cutscene/actors/equip': nothing,
  })
  await page.getByRole('button', { name: 'Remove c2130_9000' }).click()
  expect(sent('cutscene/actors/remove')).toEqual([{ view: 0, actor: 51 }])
  await page.getByRole('combobox', { name: /CUTSCENE_ActorsTool_Equip_Header/ }).click()
  await screen.getByRole('option', { name: 'CUTSCENE_ActorsTool_Equip_Player' }).click()
  expect(sent('cutscene/actors/equip')).toEqual([{ view: 0, actor: 50, value: 0 }])

  const add = page.getByRole('button', { name: 'CUTSCENE_Actor_Add', exact: true })
  await expect.element(add).toBeDisabled()
  // It is one already
  await expect.element(page.getByRole('option', { name: /c2130_9000/ })).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('option', { name: /c2140_9000/ }).click()
  await expect.element(page.getByText('Named c2140_9000')).toBeVisible()
  await expect.element(add).toBeEnabled()
  await add.click()
  await expect.element(page.getByText('Named c2140_9000')).not.toBeInTheDocument()
  expect(sent('cutscene/actors/add')).toEqual([
    {
      view: 0,
      cut: 20,
      source: { kind: 'part', name: 'c2140_9000' },
      character: 'c2140',
      animation: 'a000_000000',
      loops: true,
      position: [9, 9, 9],
      facing: 20,
      equip: null,
    },
  ])
  // A new part needs the map in the Map Editor
  await page.getByRole('radio', { name: 'CUTSCENE_ActorsTool_New_Dummy' }).click()
  await expect.element(page.getByRole('button', { name: 'CUTSCENE_ActorsTool_Load_Map' })).toBeVisible()
})

test('what is shown and played', async () => {
  const { page, sent } = await setup(Filters, { 'settings/set': nothing } as MockHandlers)
  await expect.element(page.getByRole('checkbox', { name: 'CUTSCENE_FiltersTool_Map_Assets' })).toBeDisabled()
  await page.getByRole('checkbox', { name: 'CUTSCENE_FiltersTool_Fades' }).click()
  await vi.waitFor(() => expect(JSON.stringify([...sent('settings/set')])).toContain('CutsceneEditor_Display_Fades'))
})
