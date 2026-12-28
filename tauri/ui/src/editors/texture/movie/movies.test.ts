import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type {
  ItemIconState,
  MovieInstance,
  MovieNode,
  MovieScene,
  MovieSubstitute,
} from '../../../bindings/ed-texture/movies'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Panel from '../Panel.test.svelte'
import ItemIconInjector from '../tools/ItemIconInjector.svelte'
import '../tools/panels'
import ScaleformConfiguration from '../tools/ScaleformConfiguration.svelte'
import '../ui/panels'
import { drawOrder, fit, hiddenOf, namePath, pick, plainText, shifts, tint, toScene, zoomAt } from './scene'
import Files from './panels/Files.svelte'
import Properties from './panels/Properties.svelte'
import Textures from './panels/Textures.svelte'
import Tpfs from './panels/Tpfs.svelte'
import Viewer from './panels/Viewer.svelte'

setTexts({
  TEXVIEW_IconInjector_Cell_Found: 'On {0}',
  TEXVIEW_IconInjector_Movies: '{0} of {1} movies, {2} show it',
  TEXVIEW_IconInjector_No_Page: 'No page {0}, only {1}',
  TEXVIEW_IconInjector_Sheet_Label: '{0} ({1})',
  TEXVIEW_List_Options: '{0}: options',
  TEXVIEW_List_Search: '{0}: search',
  TEXVIEW_Movie_Badge_Animated: '{0} keyframes',
  TEXVIEW_Movie_Hide: 'Hide {0}',
  TEXVIEW_Movie_Label_Frame: 'Frame {0}',
  TEXVIEW_Movie_Section_Labels: 'Labels ({0})',
  TEXVIEW_Movie_Show: 'Show {0}',
  TEXVIEW_ScaleformConfig_Open_Movie: '{0}: {1} missing',
  TEXVIEW_ScaleformConfig_Substitute_Found: 'Found {0}',
})

const place = (x: number, y: number): MovieNode['world'] => [1, 0, 0, 1, x, y]
const node = (origin: number, character: number, more: Partial<MovieNode> = {}): MovieNode => ({
  parent: null,
  origin,
  depth: 1,
  character,
  name: null,
  clipDepth: null,
  hidden: false,
  keyframes: 1,
  filters: false,
  local: place(0, 0),
  world: place(0, 0),
  mult: [1, 1, 1, 1],
  add: [0, 0, 0, 0],
  bounds: null,
  worldBounds: null,
  drawn: true,
  shows: true,
  ...more,
})
const scene: MovieScene = {
  stage: [0, 0, 400, 300],
  frameRate: 30,
  version: 9,
  frameCount: 3,
  labels: [{ tag: 12, frame: 2, name: 'Open' }],
  nodes: [
    node(1, 9, { name: 'Window', local: place(100, 50), world: place(100, 50), worldBounds: [100, 50, 200, 100] }),
    node(4, 5, { parent: 0, bounds: [0, 0, 100, 50], world: place(100, 50), worldBounds: [100, 50, 200, 100] }),
    node(6, 7, {
      parent: 0,
      name: 'Icon',
      depth: 3,
      keyframes: 2,
      bounds: [0, 0, 20, 20],
      local: place(10, 5),
      world: place(110, 55),
      worldBounds: [110, 55, 130, 75],
    }),
    node(2, 8, { depth: 2, name: 'Title', bounds: [0, 0, 80, 20], local: place(10, 10), world: place(10, 10) }),
  ],
  characters: {
    5: { kind: 'Shape', fill: { kind: 'Solid', color: [0, 0, 1, 1] } },
    7: { kind: 'Image', file: 'MENU_Icon.tga', width: 20, height: 20 },
    8: { kind: 'Text', text: '<p>Hi</p>', html: true, fontHeight: 12, align: 0, margin: 0, color: [1, 1, 1, 1] },
    9: { kind: 'Sprite' },
  },
  images: [
    { file: 'MENU_Icon.tga', width: 20, height: 20 },
    { file: 'MENU_Glow.tga', width: 8, height: 8 },
  ],
}
const instance: MovieInstance = {
  path: 'Window/Icon',
  shows: 'Image',
  sprite: 9,
  spriteUses: 2,
  filters: [],
  blendMode: null,
  className: null,
  scale: [1, 1],
  rotation: 0,
  multiply: [256, 256, 256, 256],
  add: [0, 0, 0, 0],
  character: { kind: 'Image', file: 'MENU_Icon.tga', width: 20, height: 20 },
}

const nothing = () => null
const PATH = '/menu/01_000_fe.gfx'
let project = 950
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({ 'texture/movies': [{ id: 1, cells: [PATH, '1', '1'] }] })
  const mock = mockBackend({
    ...lists.handlers,
    'texture/movies/any': () => true,
    'texture/movie/state': () => ({ movies: true, path: PATH, doc: 3 }),
    'texture/movie/mode': nothing,
    'texture/movie/scene': () => scene,
    'texture/movie/instance': () => instance,
    'texture/movie/edit': () => ({ docs: [], ids: 'All' as const, reveal: null }),
    'texture/movie/images/version': () => '1',
    'texture/movie/images/reload': nothing,
    'texture/movie/images': ({ names }) =>
      names.map((name) =>
        name.includes('Glow') ? null : { source: `${name} in 01_common`, width: 2, height: 2, substitute: false },
      ),
    'texture/movie/image/pixels': () => new ArrayBuffer(8 + 16),
    'settings/get': () => ({}),
    'settings/set': nothing,
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const edits = () => (sent('texture/movie/edit') as { instance: number[]; edit: unknown }[]).map((args) => args)
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'texture', view: 0, change: 'Active' })
  return { page, mock, sent, edits, changed, id }
}

test('a view changes between textures and movies', async () => {
  const { page, sent } = await setup(Files)
  await expect.element(page.getByRole('option', { name: `${PATH} *` })).toBeVisible()
  await page.getByRole('combobox', { name: /^TEXVIEW_Mode/ }).click()
  await screen.getByRole('option', { name: 'TEXVIEW_Mode_Texture' }).click()
  await vi.waitFor(() => expect(sent('texture/movie/mode')).toEqual([{ view: 0, movies: false }]))
})

test('a movie is opened once', async () => {
  const { page, sent, changed } = await setup(Files, {
    'texture/movie/state': () => ({ movies: true, path: PATH, doc: null }),
    'texture/movie/read': () => {
      throw { kind: 'InvalidData', message: 'Not a movie', details: null }
    },
  })
  await vi.waitFor(() => expect(sent('texture/movie/read')).toEqual([{ view: 0 }]))
  changed()
  await expect.element(page.getByRole('option', { name: `${PATH} *` })).toBeVisible()
  expect(sent('texture/movie/read')).toHaveLength(1)
})

test('the display list opens, hides and finds instances', async () => {
  const { page } = await setup(Tpfs)
  const row = (name: string) => page.getByRole('treeitem').filter({ hasText: name })
  await expect.element(row('[1] Window')).toBeVisible()
  expect(page.getByRole('treeitem').elements()).toHaveLength(2)
  await row('[1] Window').click()
  await userEvent.keyboard('{ArrowRight}{ArrowDown}{ArrowDown}')
  await expect.element(row('[3] Icon')).toHaveAttribute('aria-selected', 'true')
  await expect.element(row('[3] Icon').getByText('[2 keyframes]')).toBeVisible()
  await userEvent.keyboard('{ArrowLeft}')
  await expect.element(row('[1] Window')).toHaveAttribute('aria-selected', 'true')
  await userEvent.keyboard('{ArrowLeft}')
  await vi.waitFor(() => expect(page.getByRole('treeitem').elements()).toHaveLength(2))

  await page.getByRole('button', { name: /^Hide \[1\] Window/ }).click()
  await expect.element(page.getByRole('button', { name: /^Show \[1\] Window/ })).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_Cog_Movie_Show_All' }).click()
  await expect.element(page.getByRole('button', { name: /^Hide \[1\] Window/ })).toBeVisible()

  // What fits is shown with what it is in
  await page.getByRole('textbox', { name: /: search/ }).fill('window/ic')
  await expect.element(row('[3] Icon')).toBeVisible()
  expect(page.getByRole('treeitem').elements()).toHaveLength(2)
})

async function stageAtActualSize() {
  const { page, edits } = await setup(Viewer)
  const stage = page.getByRole('application')
  await expect.element(stage).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_Cog_Movie_Actual_Size' }).click()
  await expect.element(page.getByText('100%')).toBeVisible()
  const box = stage.element().getBoundingClientRect()
  // The stage of 400 x 300 is in the middle
  const send = (type: string, x: number, y: number) =>
    stage.element().dispatchEvent(
      new PointerEvent(type, {
        clientX: box.left + (box.width - 400) / 2 + x,
        clientY: box.top + (box.height - 300) / 2 + y,
        bubbles: true,
        cancelable: true,
        pointerId: 1,
      }),
    )
  // No pointer of the browser has this id
  stage.element().setPointerCapture = () => {}
  return { stage, send, edits }
}

test('an instance is selected and moved on the stage', async () => {
  const { stage, send, edits } = await stageAtActualSize()
  send('pointerdown', 120, 65)
  send('pointermove', 121, 66)
  send('pointerup', 121, 66)
  await expect.element(stage).toHaveAccessibleName('TEXVIEW_Movie_Window_Stage: Window/Icon')
  expect(edits()).toEqual([])

  send('pointerdown', 120, 65)
  send('pointermove', 140, 75)
  send('pointerup', 140, 75)
  const move = (x: number, y: number) => ({
    view: 0,
    movie: 3,
    frames: { root: 0, sprites: {} },
    instance: [1, 6],
    edit: { kind: 'Move', x, y, whole: true },
  })
  await vi.waitFor(() => expect(edits()).toEqual([move(20, 10)]))
  await userEvent.keyboard('{Shift>}{ArrowLeft}{/Shift}')
  await vi.waitFor(() => expect(edits()[1]).toEqual(move(-10, 0)))

  // Escape leaves a drag, then the selection
  send('pointerdown', 120, 65)
  send('pointermove', 140, 75)
  await userEvent.keyboard('{Escape}')
  send('pointerup', 140, 75)
  await userEvent.keyboard('{Backspace}')
  await expect.element(stage).toHaveAccessibleName('TEXVIEW_Movie_Window_Stage: Window')
  await userEvent.keyboard('{Escape}')
  await expect.element(stage).toHaveAccessibleName('TEXVIEW_Movie_Window_Stage')
  expect(edits()).toHaveLength(2)
})

test.each(['MacIntel', 'Win32', 'Linux x86_64'])(
  'Meta release only clears Space-pan on macOS (%s)',
  async (platform) => {
    const { stage, send, edits } = await stageAtActualSize()
    const box = stage.element()
    box.focus()
    const sendKey = (type: string, key: string, code: string, metaKey = false) =>
      box.dispatchEvent(new KeyboardEvent(type, { key, code, metaKey, bubbles: true, cancelable: true }))
    expect(sendKey('keydown', ' ', 'Space')).toBe(false)
    sendKey('keydown', 'Meta', 'MetaLeft', true)
    const device = vi.spyOn(Navigator.prototype, 'platform', 'get').mockReturnValue(platform)
    try {
      sendKey('keyup', 'Meta', 'MetaLeft')
    } finally {
      device.mockRestore()
    }
    if (platform !== 'MacIntel') {
      // With Space still held the drag should pan, carrying the icon to its new position.
      send('pointerdown', 120, 65)
      send('pointermove', 220, 65)
      send('pointerup', 220, 65)
      await expect.element(stage).toHaveAccessibleName('TEXVIEW_Movie_Window_Stage')
      expect(edits()).toEqual([])
      sendKey('keyup', ' ', 'Space')
      send('pointerdown', 220, 65)
      send('pointermove', 240, 75)
      send('pointerup', 240, 75)
    } else {
      send('pointerdown', 120, 65)
      send('pointermove', 140, 75)
      send('pointerup', 140, 75)
    }
    await vi.waitFor(() => expect(edits()).toMatchObject([{ instance: [1, 6], edit: { kind: 'Move', x: 20, y: 10 } }]))
  },
)

test('another frame is shown by its label', async () => {
  const { page, sent } = await setup(Viewer)
  await page.getByRole('combobox', { name: /TEXVIEW_Movie_Go_To_Label/ }).click()
  await screen.getByRole('option', { name: 'Open (2)' }).click()
  await expect.element(page.getByText('Frame 2')).toBeVisible()
  expect(sent('texture/movie/scene').at(-1)).toEqual({ movie: 3, frames: { root: 2, sprites: {} } })
})

test('the images of a movie', async () => {
  const { page, sent } = await setup(Textures)
  await expect.element(page.getByRole('button', { name: /MENU_Glow.tga.*Image_Missing/ })).toBeVisible()
  await page.getByRole('button', { name: 'MENU_Icon.tga', exact: true }).click()
  await expect.element(page.getByText('MENU_Icon.tga in 01_common')).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_Movie_Images_Reload' }).click()
  await vi.waitFor(() => expect(sent('texture/movie/images/reload')).toHaveLength(1))
})

test('the labels can be renamed once that is allowed', async () => {
  const { page, edits } = await setup(Properties)
  await expect.element(page.getByText('TEXVIEW_Movie_No_Selection')).toBeVisible()
  await page.getByRole('button', { name: 'KIT_Toggle_Section' }).click()
  await expect.element(page.getByText('Open', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: /: options/ }).click()
  await screen.getByRole('menuitemcheckbox', { name: /TEXVIEW_Movie_Allow_Rename/ }).click()
  const field = page.getByRole('textbox', { name: 'Frame 2' })
  await field.fill('Close')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(edits()).toMatchObject([{ instance: [], edit: { kind: 'Label', tag: 12, value: 'Close' } }]),
  )
})

test('the fields of an instance', async () => {
  // Both panels are of the same view
  const { page, edits, id } = await setup(Tpfs)
  await page.getByRole('treeitem').filter({ hasText: '[1] Window' }).click()
  await userEvent.keyboard('{ArrowRight}{ArrowDown}{ArrowDown}')
  const fields = await render(Panel, { of: Properties, project: id })
  const x = fields.getByRole('textbox', { name: 'TEXVIEW_Movie_Field_X', exact: true })
  await expect.element(x).toHaveValue('10')
  await x.fill('12.5')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(edits()).toMatchObject([{ instance: [1, 6], edit: { kind: 'X', value: 12.5, whole: true } }]),
  )
  await fields.getByRole('textbox', { name: 'TEXVIEW_Movie_Field_File_Name' }).fill('MENU_Other.tga')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(edits()[1]).toMatchObject({ edit: { kind: 'ImageFile', value: 'MENU_Other.tga' } }))
})

test('an image is shown in place of another', async () => {
  const entries: MovieSubstitute[] = [{ placeholder: 'MENU_Old', substitute: 'MENU_New' }]
  const { page, sent } = await setup(ScaleformConfiguration, {
    'texture/movie/substitutes': () => ({ path: '/project/Scaleform.json', entries }),
    'texture/movie/images/names': () => ['MENU_Icon', 'MENU_Icon_2', 'Other'],
    'texture/movie/substitutes/set': nothing,
    'texture/movie/substitutes/remove': nothing,
  })
  await page.getByRole('button', { name: 'KIT_Toggle_Section' }).click()
  await page.getByRole('button', { name: 'MENU_Glow', exact: true }).click()
  const [placeholder, substitute] = ['Placeholder', 'Substitute'].map((name) =>
    page.getByRole('textbox', { name: `TEXVIEW_ScaleformConfig_${name}` }),
  )
  await expect.element(placeholder!).toHaveValue('MENU_Glow')
  await substitute!.fill('icon')
  await page.getByRole('button', { name: 'MENU_Icon_2', exact: true }).click()
  await expect.element(page.getByText('Found MENU_Icon_2 in 01_common')).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_ScaleformConfig_Set' }).click()
  await vi.waitFor(() =>
    expect(sent('texture/movie/substitutes/set')).toEqual([{ placeholder: 'MENU_Glow', substitute: 'MENU_Icon_2' }]),
  )
  await expect.element(placeholder!).toHaveValue('')
  await page.getByRole('button', { name: 'TEXVIEW_ScaleformConfig_Edit' }).click()
  await expect.element(substitute!).toHaveValue('MENU_New')
  await page.getByRole('button', { name: 'TEXVIEW_ScaleformConfig_Remove' }).click()
  await vi.waitFor(() => expect(sent('texture/movie/substitutes/remove')).toEqual([{ placeholder: 'MENU_Old' }]))
})

test('an icon is put on a sheet and into the movies', async () => {
  const found = (id: number): ItemIconState => ({
    name: `MENU_ItemIcon_${id}`,
    movies: [
      { name: '01_001', hasPage: id < 1000, shows: id === 1 },
      { name: '02_010', hasPage: false, shows: false },
    ],
    pages: [0],
    sheets: [
      { atlas: 4, name: 'SB_Icon_00', icons: 7, hasIcon: id === 1 },
      { atlas: 5, name: 'Other', icons: 0, hasIcon: false },
    ],
    docs: [3],
  })
  const report = { applied: 2, files: 2, failed: [], message: 'Added the icon' }
  const { page, sent } = await setup(ItemIconInjector, {
    'texture/item-icon/scan': () => true,
    'texture/item-icon/state': ({ id }) => found(id),
    'texture/item-icon/add': () => report,
  })
  const id = page.getByRole('textbox', { name: 'TEXVIEW_IconInjector_Id' })
  const add = page.getByRole('button', { name: /^TEXVIEW_IconInjector_Add/ })
  await id.fill('1')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('On SB_Icon_00')).toBeVisible()
  // Every movie shows it already
  await expect.element(add).toBeDisabled()
  await id.fill('5000')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('No page 5, only 0–999')).toBeVisible()
  await id.fill('8')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('1 of 2 movies, 0 show it')).toBeVisible()
  await expect.element(add).toBeDisabled()
  await page.getByRole('textbox', { name: 'TEXVIEW_IconInjector_Image' }).fill('"/in/a.png"')
  await page.getByRole('combobox', { name: /^TEXVIEW_IconInjector_Sheet/ }).click()
  await screen.getByRole('option', { name: 'Other (0)' }).click()
  await add.click()
  await vi.waitFor(() =>
    expect(sent('texture/item-icon/add')).toEqual([{ view: 0, id: 8, image: '/in/a.png', atlas: 5 }]),
  )
  await expect.element(page.getByRole('status')).toHaveTextContent('Added the icon')
})

test('what is under a place, and what moves with an instance', () => {
  const made = toScene(scene)
  const [window, shape, icon, title] = made.nodes
  expect([window, icon].map((node) => namePath(node!))).toEqual(['Window', 'Window/Icon'])
  const order = drawOrder(made, new Set())
  expect(order).toEqual([shape, icon, title])
  expect(pick(order, { x: 115, y: 60 })).toBe(icon)
  expect(pick(order, { x: 150, y: 90 })).toBe(shape)
  expect(pick(order, { x: 300, y: 200 })).toBeUndefined()
  expect(drawOrder(made, hiddenOf(made, new Set([window!.key])))).toEqual([title])
  const moved = shifts(made, window!, { x: 3.01, y: 0 })
  expect(moved.get(icon!)).toEqual({ x: 3, y: 0 })
  expect(moved.has(title!)).toBe(false)
})

test('the zoom keeps the place under the pointer', () => {
  const camera = fit([0, 0, 400, 300], 800, 800)
  expect(camera.zoom).toBeCloseTo(1.9)
  const at = { x: 500, y: 300 }
  const next = zoomAt(camera, at, 4)
  expect((at.x - next.x) / next.zoom).toBeCloseTo((at.x - camera.x) / camera.zoom)
  expect(zoomAt(camera, at, 100).zoom).toBe(16)
})

test('texts without tags, and colors', () => {
  expect(plainText('<p>One &amp; <b>two</b></p><p>three<br/>four</p>', true)).toBe('One & two\nthree\nfour')
  expect(plainText('a < b\r\n', false)).toBe('a < b')
  expect(tint([1, 0.5, 0, 1], { mult: [0.5, 1, 1, 1], add: [0, 0.75, -1, 0] })).toEqual([0.5, 1, 0, 1])
})
