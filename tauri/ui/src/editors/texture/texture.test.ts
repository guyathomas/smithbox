import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { TextureContainerState, TextureEntry, TpfInfo } from '../../bindings/ed-texture/bank'
import type { TextureViewState } from '../../bindings/ed-texture/edit'
import type { TexturePart } from '../../bindings/ed-texture/pictures'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { look, setLook, setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps } from '$lib/props/testing'
import type { CellInfo, CellUses, LayoutState, LowSheet } from '../../bindings/ed-texture/layouts'
import Layout from './layout/Layout.svelte'
import { cellAt, resized, snapTo } from './layout/shared.svelte'
import Panel from './Panel.test.svelte'
import './tools/panels'
import Transfer from './tools/Transfer.svelte'
import FileList from './ui/FileList.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'
import { sharedOf } from './ui/shared.svelte'
import TextureList from './ui/TextureList.svelte'
import TpfList from './ui/TpfList.svelte'
import Viewer from './ui/Viewer.svelte'
import { levelFor, partOf, toPixel, zoomIn, zoomOut } from './ui/zoom'

setTexts({
  TEXVIEW_Export_Done: 'Exported {0} of {1}',
  TEXVIEW_Layout_Aliases: 'Same: {0}',
  TEXVIEW_Layout_Checks_Header: 'Checks ({0})',
  TEXVIEW_Layout_Selected_Count: '{0} are selected',
  TEXVIEW_Layout_Source_Binder: '{1} in {0}',
  TEXVIEW_Layout_Source_Counts: '{0} cells, {1} x {2}',
  TEXVIEW_Layout_Status_Generated: 'Added {0}',
  TEXVIEW_Layout_Twin_Info: '{0}: {1} x {2}, {3} cells, {4}',
  TEXVIEW_Layout_Twin_Missing: '{0} are missing: {1}',
  TEXVIEW_Layout_Used_By_Count: '{0} show it, {1} do not',
  TEXVIEW_List_Options: '{0}: options',
  TEXVIEW_List_Search: '{0}: search',
  TEXVIEW_TexExport_Log_Exported_Texture: 'Exported {0}',
  TEXVIEW_TexImport_Read_Only_Platform: 'Only for {0}',
  TEXVIEW_Viewer_Pixel: 'at {0}, {1}',
})

const PATH = '/chr/c2010.texbnd.dcx'
const tpf: TpfInfo = {
  id: 5,
  name: 'c2010.tpf',
  stem: 'c2010',
  textures: 2,
  modified: false,
  unreadable: false,
  editable: true,
  platform: null,
}
const entry = (id: number, name: string): TextureEntry => ({ id, name, width: 512, height: 256, format: 'BC7_UNORM' })
const container: TextureContainerState = {
  doc: 3,
  path: PATH,
  name: 'c2010',
  kind: 'Binder',
  isOwn: true,
  unsaved: false,
  tpfs: [tpf],
  version: 1,
}
const state: TextureViewState = {
  view: 0,
  container: PATH,
  doc: 3,
  tpf: 5,
  texture: 8,
  copied: 0,
  version: 1,
}

const sheet = { texture: 8, name: 'SB_Icons', width: 512, height: 256 }
const cell = (id: number, name: string, x: number, y: number, size: number): CellInfo => ({
  id,
  name,
  rect: { x, y, width: size, height: size },
  half: null,
  original: null,
})
const cells = [
  cell(1, 'icon_1.png', 0, 0, 64),
  cell(2, 'icon_2.png', 64, 0, 64),
  cell(3, 'same_as_2.png', 64, 0, 64),
  cell(4, 'inside.png', 80, 16, 16),
]
const withLayout = (selected: number[] = [], more: Partial<LayoutState['layout'] & object> = {}): LayoutState => ({
  sheet,
  layout: {
    file: 'Layout\\SB_Icons.layout',
    source: { kind: 'Binder', path: '/menu/hi/01_common.sblytbnd.dcx' },
    problem: null,
    unsaved: false,
    cells,
    selected,
    issues: [],
    ...more,
  },
  canCreate: false,
  docs: [3, 4],
})
const noChange = { docs: [], ids: 'All' as const, reveal: null, version: 1 }

/** The pixels asked for, each in one colour. */
function pixels({ level, x, y, width, height }: TexturePart): ArrayBuffer {
  const by = 2 ** (level ?? 0)
  const [columns, rows] = [Math.ceil(width / by), Math.ceil(height / by)]
  const bytes = new ArrayBuffer(20 + columns * rows * 4)
  const head = new DataView(bytes)
  for (const [at, value] of [level ?? 0, x / by, y / by, columns, rows].entries()) head.setUint32(at * 4, value, true)
  new Uint8Array(bytes, 20).fill(255)
  return bytes
}

const nothing = () => null
let project = 900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(1100, 750)
  const lists = fakeLists({
    'texture/files': [
      { id: 1, cells: [PATH, 'Giant', 'c2010', '1', '1', ''] },
      { id: 2, cells: ['/chr/c3000.texbnd.dcx', '', 'c3000', '', '', ''] },
      { id: 3, cells: ['/map/m10/m10_0000.tpfbhd', '', 'm10_0000', '', '', '1'] },
    ],
    'texture/tpfs': [
      { id: 5, cells: ['c2010.tpf', '1', ''] },
      { id: 6, cells: ['broken.tpf', '', '1'] },
    ],
    'texture/textures': [
      { id: 7, cells: ['c2010_a'] },
      { id: 8, cells: ['c2010_n'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'texture/files/categories': () => ['Characters', 'Parts'],
    'texture/files/status-version': () => 1,
    'texture/view/state': () => state,
    'texture/layout/state': () => ({ sheet, layout: null, canCreate: false, docs: [3] }),
    'texture/container/state': () => container,
    'texture/container/statuses': () => ({ container: 'Modified', missing: false, tpfs: [] }),
    'texture/tpf/textures': () => ({ doc: 3, textures: [entry(7, 'c2010_a'), entry(8, 'c2010_n')], version: 1 }),
    'texture/import/formats': () => [{ format: 98, label: 'BC7_UNORM' }],
    'texture/image/info': () => ({
      format: 'BC7_UNORM',
      kind: 'Texture',
      levels: [512, 256, 128].map((width) => ({ width, height: width / 2, slices: 1 })),
    }),
    'texture/image/pixels': (part) => pixels(part),
    'settings/get': () => ({ TextureViewerToolbar_ExportTextureLocation: '/out' }),
    'settings/set': nothing,
    'platform/write-clipboard': nothing,
    ...more,
  })
  const id = ++project
  const page = await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'texture', view: 0, change: 'Active' })
  return { page, mock, sent, changed, id, lists }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('the containers of a category', async () => {
  const { page, sent } = await setup(FileList, { 'texture/container/copy-to-project': nothing })
  await expect.element(page.getByRole('option', { name: /c2010.* \* ?Giant/ })).toBeVisible()
  const toProject = page.getByRole('button', { name: 'TEXVIEW_ContainerList_Context_Copy_to_Project' })
  await expect.element(toProject).toBeDisabled()
  await page.getByRole('option', { name: /c3000/ }).click({ button: 'right' })
  await item('TEXVIEW_ContainerList_Context_Copy_to_Project').click()
  await vi.waitFor(() => expect(sent('texture/container/copy-to-project')).toEqual([{ path: '/chr/c3000.texbnd.dcx' }]))
  await page.getByRole('textbox', { name: /: search/ }).fill('giant')
  await vi.waitFor(() =>
    expect(sent('list/refresh').at(-1)).toMatchObject({
      args: { view: 0, category: 'Characters', text: 'giant', exact: false },
    }),
  )
  await page.getByRole('option', { name: /m10_0000/ }).click({ button: 'right' })
  await expect.element(item('TEXVIEW_ContainerList_Context_Copy_As')).toBeDisabled()
})

test('the container menu can shorten aliases or follow the general wrapping setting', async ({ onTestFinished }) => {
  const wrap = look.Interface_Alias_Wordwrap_General
  onTestFinished(() => setLook({ Interface_Alias_Wordwrap_General: wrap }))
  setLook({ Interface_Alias_Wordwrap_General: true })
  const settings = { TextureViewer_File_List_Truncate_Aliases: true }
  const { page, mock, sent, lists } = await setup(FileList, {
    'settings/get': () => ({ ...settings }),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
  })
  const long = 'Giant'.repeat(120)
  lists.rows['texture/files'] = [
    { id: 1, cells: [PATH, long, 'c2010', '1', '1', ''] },
    { id: 2, cells: ['/chr/c3000.texbnd.dcx', '', 'c3000', '', '', ''] },
  ]
  lists.changed(mock)
  const alias = page.getByText(long, { exact: true })
  const first = () => page.getByRole('option', { name: /Giant/ }).element().getBoundingClientRect()
  const next = () => page.getByRole('option', { name: /c3000/ }).element().getBoundingClientRect()
  await expect.element(alias).toHaveClass('cut')
  await page.getByRole('button', { name: /: options/ }).click()
  await item('TEXVIEW_Cog_Container_Aliases').click()
  const toggle = screen.getByRole('menuitemcheckbox', { name: 'EDITOR_Alias_Truncate' })
  await expect.element(toggle).toBeChecked()
  await toggle.click()
  await expect.element(alias).toHaveClass('wrap')
  await vi.waitFor(() => {
    expect(first().height).toBeGreaterThan(next().height)
    expect(next().top).toBeGreaterThanOrEqual(first().bottom - 1)
  })
  setLook({ Interface_Alias_Wordwrap_General: false })
  await expect.element(alias).toHaveClass('full')
  await vi.waitFor(() => expect(first().height).toEqual(next().height))
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { TextureViewer_File_List_Truncate_Aliases: false } }]),
  )
})

test('a container is opened once it is selected', async () => {
  let isOpen = false
  const { page, sent, changed } = await setup(FileList, {
    'texture/view/state': () => (isOpen ? state : { ...state, doc: null, tpf: null, texture: null }),
    'texture/view/read': () => {
      isOpen = true
      return null
    },
  })
  await vi.waitFor(() => expect(sent('texture/view/read')).toEqual([{ view: 0 }]))
  changed()
  await expect.element(page.getByRole('option', { name: /c3000/ })).toBeVisible()
  expect(sent('texture/view/read')).toHaveLength(1)
})

test('one that cannot be read is not tried again and again', async () => {
  const { page, sent, changed } = await setup(TpfList, {
    'texture/view/state': () => ({ ...state, doc: null, tpf: null, texture: null }),
  })
  changed()
  await expect.element(page.getByRole('textbox', { name: /: search/ })).toBeVisible()
  expect(sent('texture/view/read')).toEqual([])
})

test('a copy of a container gets another name', async () => {
  const { page, sent } = await setup(FileList, {
    'texture/container/copy-as-problem': ({ name }) => (name === 'c9000' ? null : 'It is taken'),
    'texture/container/copy-as': () => '/chr/c9000.texbnd.dcx',
  })
  await page.getByRole('option', { name: /c3000/ }).click({ button: 'right' })
  await item('TEXVIEW_ContainerList_Context_Copy_As').click()
  const box = screen.getByRole('dialog')
  const accept = box.getByRole('button', { name: 'TEXVIEW_NamePrompt_Accept' })
  await expect.element(box.getByText('It is taken')).toBeVisible()
  await expect.element(accept).toBeDisabled()
  await box.getByRole('textbox').fill('c9000')
  await accept.click()
  await expect.element(box).not.toBeInTheDocument()
  expect(sent('texture/container/copy-as')).toEqual([{ path: '/chr/c3000.texbnd.dcx', name: 'c9000' }])
})

test('the TPFs of a container', async () => {
  const { page, sent } = await setup(TpfList, {
    'texture/tpf/duplicate': nothing,
    'texture/tpf/name-problem': nothing,
    'texture/tpf/rename': nothing,
    'texture/export': () => ({ files: ['/out/c2010.tpf'], failed: [], exists: null }),
  })
  await expect.element(page.getByRole('option', { name: 'c2010.tpf *' })).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_InternalFileList_Context_Duplicate_TPF' }).click()
  await vi.waitFor(() => expect(sent('texture/tpf/duplicate')).toEqual([{ view: 0, tpf: 5 }]))
  await page.getByRole('button', { name: 'TEXVIEW_InternalFileList_Context_Rename_TPF' }).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByRole('textbox')).toHaveValue('c2010')
  await box.getByRole('textbox').fill('mine')
  await box.getByRole('button', { name: 'TEXVIEW_NamePrompt_Accept' }).click()
  await vi.waitFor(() => expect(sent('texture/tpf/rename')).toEqual([{ view: 0, tpf: 5, name: 'mine' }]))
  await page.getByRole('button', { name: 'TEXVIEW_Cog_Tpf_Export_TPF' }).click()
  await vi.waitFor(() =>
    expect(sent('texture/export')).toEqual([{ what: { kind: 'Tpf', tpf: 5 }, folder: '/out', format: null }]),
  )
})

test('a container of the project is compared with that of the game once', async () => {
  const { page, sent, changed } = await setup(TpfList, {
    'texture/container/statuses': () => ({ container: 'None', missing: true, tpfs: [] }),
    'texture/container/compare': nothing,
  })
  await vi.waitFor(() => expect(sent('texture/container/compare')).toEqual([{ path: PATH }]))
  changed()
  await expect.element(page.getByRole('option', { name: 'c2010.tpf *' })).toBeVisible()
  expect(sent('texture/container/compare')).toHaveLength(1)
})

test('textures of a console can be looked at but not changed', async () => {
  const { page } = await setup(TextureList, {
    'texture/container/state': () => ({ ...container, tpfs: [{ ...tpf, editable: false, platform: 'PS4' }] }),
  })
  await expect.element(page.getByRole('option', { name: 'c2010_n' })).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'TEXVIEW_TextureList_Context_Action_Delete' })).toBeDisabled()
  await expect.element(page.getByRole('button', { name: 'TEXVIEW_TextureList_Context_Action_Export' })).toBeEnabled()
})

test('a texture is replaced by an image', async () => {
  const report = { applied: 1, files: 1, failed: [], message: 'Imported 1 of 1' }
  const { page, sent } = await setup(TextureList, {
    'platform/pick-file': () => '/in/rock.png',
    'texture/import/replace': () => report,
    'texture/entry/delete': nothing,
  })
  await page.getByRole('button', { name: 'TEXVIEW_TextureList_Context_Action_Replace' }).click()
  await vi.waitFor(() =>
    expect(sent('texture/import/replace')).toEqual([{ view: 0, texture: 8, file: '/in/rock.png' }]),
  )
  await page.getByRole('button', { name: 'TEXVIEW_TextureList_Context_Action_Delete' }).click()
  await vi.waitFor(() => expect(sent('texture/entry/delete')).toEqual([{ view: 0, texture: 8 }]))
})

test('the viewer shows the level that fits the zoom', async () => {
  const { page, sent } = await setup(Viewer)
  const parts = () => sent('texture/image/pixels') as TexturePart[]
  await expect.element(page.getByText(/512 x 256, BC7_UNORM/)).toBeVisible()
  await vi.waitFor(() => expect(parts().at(-1)).toMatchObject({ texture: 8, level: 0, x: 0, y: 0, width: 512 }))
  const region = page.getByRole('region', { name: 'c2010_n' })
  const canvas = region.element().querySelector('canvas')!
  await vi.waitFor(() => expect(canvas.width).toBe(512))

  const out = page.getByRole('button', { name: 'TEXVIEW_Cog_Viewer_Zoom_Out' })
  for (let i = 0; i < 6; i++) await out.click()
  await expect.element(page.getByText('40%')).toBeVisible()
  await vi.waitFor(() => expect(parts().at(-1)).toMatchObject({ level: 1 }))
  await vi.waitFor(() => expect(canvas.width).toBe(256))
  await page.getByRole('button', { name: 'TEXVIEW_Cog_Viewer_Zoom_Reset' }).click()
  await expect.element(page.getByText('100%')).toBeVisible()

  await region.hover({ position: { x: 20, y: 30 } })
  await expect.element(page.getByText(/^at 20, (29|30)$/)).toBeVisible()
  await page.getByRole('button', { name: /: options/ }).click()
  await item('TEXVIEW_Viewer_Level').hover()
  await screen.getByRole('menuitemcheckbox', { name: '2: 128 x 64' }).click()
  await expect.element(page.getByText(/128 x 64, BC7_UNORM/)).toBeVisible()
  await vi.waitFor(() => expect(parts().at(-1)).toMatchObject({ level: 2 }))
})

test('Ctrl and the wheel zoom where the pointer is', async () => {
  const { page } = await setup(Viewer)
  const region = page.getByRole('region', { name: 'c2010_n' })
  await expect.element(region).toBeVisible()
  const element = region.element()
  const box = element.getBoundingClientRect()
  const at = { clientX: box.left + 400, clientY: box.top + 100, bubbles: true, cancelable: true }
  const wheel = (more: WheelEventInit) => element.dispatchEvent(new WheelEvent('wheel', { ...at, ...more }))
  wheel({ deltaY: -100 })
  await expect.element(page.getByText('100%')).toBeVisible()
  for (let i = 0; i < 10; i++) wheel({ deltaY: -100, ctrlKey: true })
  await expect.element(page.getByText('200%')).toBeVisible()
  element.scrollTo(300, 0)
  // The pixel 350 stays under the pointer
  for (const [zoom, deltaY] of [
    [2.1, -100],
    [2.2, -100],
    [2.3, -100],
    [2.2, 100],
  ] as const) {
    wheel({ deltaY, ctrlKey: true })
    await vi.waitFor(() => expect(Math.abs((element.scrollLeft + 400) / zoom - 350)).toBeLessThan(2))
  }
})

test('an export that would replace a file asks first', async () => {
  const { page, sent } = await setup(Viewer, {
    'settings/get': () => ({
      TextureViewerToolbar_ExportTextureLocation: '/out',
      TextureViewerToolbar_ExportTexture_DisplayConfirm: true,
    }),
    'texture/export': ({ what }) =>
      what.kind === 'Viewed' && what.overwrite
        ? { files: ['/out/c2010_n.dds'], failed: [], exists: null }
        : { files: [], failed: [], exists: 'It is there already' },
    'platform/open-folder': nothing,
  })
  await page.getByRole('button', { name: 'TEXVIEW_Tools_Action_Export_Texture' }).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByText('It is there already')).toBeVisible()
  await box.getByRole('button', { name: 'TEXVIEW_Export_Overwrite' }).click()
  await expect.element(page.getByText('Exported c2010_n.dds')).toBeVisible()
  expect(sent('texture/export')).toHaveLength(2)
  await page.getByRole('button', { name: 'TEXVIEW_TexExport_Action_Open_Export_Folder' }).click()
  await vi.waitFor(() => expect(sent('platform/open-folder')).toHaveLength(1))
  await page.getByRole('button', { name: 'TEXVIEW_Transfer_Dismiss' }).click()
  await expect.element(page.getByRole('status')).not.toBeInTheDocument()
})

test('the properties of the texture', async () => {
  const props = fakeProps([])
  const { page, sent } = await setup(Properties, props.handlers)
  await expect.element(page.getByText('TEXVIEW_Properties_Controls_Hint')).toBeVisible()
  await vi.waitFor(() =>
    expect(sent('props/rows')[0]).toMatchObject({ target: { source: 'texture/texture', objects: [8] } }),
  )
})

test('the tool imports and exports with its options', async () => {
  const { page, sent } = await setup(Transfer, {
    'platform/pick-files': () => ['/in/a.png', '/in/b.png'],
    'texture/import/add': () => ({ applied: 1, files: 2, failed: ['b.png: broken'], message: 'Imported 1 of 2' }),
    'platform/pick-folder': () => '/new',
    'texture/export': () => ({ files: ['/out/c2010_n.png'], failed: [], exists: null }),
  })
  await expect.element(page.getByText('c2010_n: 512 x 256, BC7_UNORM')).toBeVisible()
  await page.getByRole('combobox', { name: /TEXVIEW_TexImport_Format_Header/ }).click()
  await screen.getByRole('option', { name: 'BC7_UNORM' }).click()
  await vi.waitFor(() => expect(sent('settings/set')).toHaveLength(1))
  await page.getByRole('button', { name: 'TEXVIEW_TexImport_Add' }).click()
  await vi.waitFor(() =>
    expect(sent('texture/import/add')).toEqual([{ view: 0, tpf: 5, after: 8, files: ['/in/a.png', '/in/b.png'] }]),
  )
  await page.getByRole('tab', { name: 'TEXVIEW_TexExport_Header_Data_Export' }).click()
  await page.getByRole('button', { name: 'TEXVIEW_TexExport_Action_Export_Texture' }).click()
  await vi.waitFor(() => expect(sent('texture/export')).toHaveLength(1))
  const field = page.getByRole('textbox')
  await field.fill('/elsewhere')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(sent('settings/set')).toHaveLength(2))
})

/** The viewer over a layout whose selection the test's backend keeps. */
async function overlay(more: MockHandlers = {}, settings: object = {}) {
  let selected: number[] = []
  const all = await setup(Viewer, {
    'texture/layout/state': () => withLayout(selected),
    'texture/layout/select': (args) => {
      selected = args.cells
      return null
    },
    'texture/layout/change': nothing,
    'texture/layout/draw': nothing,
    'texture/layout/delete': nothing,
    'settings/get': () => ({ TextureViewerLayout_ShowCells: true, TextureViewerLayout_Snap: 1, ...settings }),
    ...more,
  })
  const region = all.page.getByRole('region', { name: 'c2010_n' })
  await vi.waitFor(() =>
    expect(region.element().querySelector('path')?.getAttribute('d')).toContain('M64 0h64v64h-64z'),
  )
  const box = region.element().getBoundingClientRect()
  /** From one place of the sheet to another, or a click. */
  function drag(from: [number, number], to: [number, number] = from, shiftKey = false) {
    const target = document.elementFromPoint(box.left + from[0], box.top + from[1])!
    const send = (type: string, [x, y]: [number, number], buttons: number) =>
      target.dispatchEvent(
        new PointerEvent(type, {
          clientX: box.left + x,
          clientY: box.top + y,
          buttons,
          shiftKey,
          isPrimary: true,
          pointerId: 1,
          bubbles: true,
        }),
      )
    send('pointermove', from, 0)
    send('pointerdown', from, 1)
    if (to !== from) send('pointermove', to, 1)
    send('pointerup', to, 0)
  }
  return { ...all, region, drag }
}

test('cells are selected with those that have their rectangle', async () => {
  const { sent, drag, region } = await overlay()
  const last = () => sent('texture/layout/select').at(-1)
  drag([70, 5])
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [2, 3] }))
  // The smallest under the pointer
  drag([85, 20], undefined, true)
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [2, 3, 4] }))
  drag([70, 5], undefined, true)
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [4] }))
  drag([300, 200])
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [] }))
  expect(sent('texture/layout/change')).toEqual([])
  drag([5, 5])
  ;(region.element() as HTMLElement).focus()
  await userEvent.keyboard('{ArrowRight}{Shift>}{ArrowUp}{/Shift}{Delete}')
  await vi.waitFor(() => expect(sent('texture/layout/delete')).toEqual([{ view: 0 }]))
  expect(sent('texture/layout/change')).toEqual([
    { view: 0, cells: [1], change: { kind: 'Move', x: 1, y: 0 } },
    { view: 0, cells: [1], change: { kind: 'Move', x: 0, y: -10 } },
  ])
  await userEvent.keyboard('{Escape}')
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [] }))
})

test('cells are dragged, resized and drawn', async () => {
  const { id, sent, drag } = await overlay({}, { TextureViewerLayout_Snap: 8 })
  const last = () => sent('texture/layout/change').at(-1)
  drag([10, 10], [31, 55])
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [1], change: { kind: 'Move', x: 24, y: 48 } }))
  // The lower right corner
  drag([62, 63], [100, 41])
  const rect = { x: 0, y: 0, width: 104, height: 40 }
  await vi.waitFor(() => expect(last()).toEqual({ view: 0, cells: [1], change: { kind: 'Place', rect } }))
  expect(sent('texture/layout/draw')).toEqual([])
  sharedOf(id).lookOf(0).drawing = true
  drag([201, 98], [161, 139])
  const drawn = { x: 160, y: 96, width: 40, height: 40 }
  await vi.waitFor(() => expect(sent('texture/layout/draw')).toEqual([{ view: 0, rect: drawn }]))
})

test('a layout that cannot be kept is only looked at', async () => {
  const { sent, drag } = await overlay({ 'texture/layout/state': () => withLayout([], { problem: 'odd' }) })
  drag([10, 10], [31, 55])
  await vi.waitFor(() => expect(sent('texture/layout/select')).toHaveLength(1))
  expect(sent('texture/layout/change')).toEqual([])
})

const low: LowSheet = {
  problem: null,
  path: '/menu/low/01_common.sblytbnd.dcx',
  width: 256,
  height: 128,
  cells: 2,
  half: true,
  missing: [1, 4],
  docs: [6],
}
const uses: CellUses = {
  kind: 'Rows',
  rows: [
    {
      param: 'EquipParamGoods',
      row: 100,
      rowName: 'Flask',
      field: 'iconId',
      group: 'Item',
      icon: 2,
      instead: null,
      link: 'param/select/-1/EquipParamGoods/100',
    },
  ],
  docs: [9],
}

test('the panel shows and changes the selected cell', async () => {
  const issues = [{ kind: 'Overlap', message: 'icon_1.png, inside.png', cells: [1, 4] }]
  const { page, sent } = await setup(Layout, {
    'texture/layout/state': () => withLayout([2, 3], { issues, unsaved: true }),
    'texture/layout/uses': () => uses,
    'texture/layout/low': () => low,
    'texture/layout/change': nothing,
    'texture/layout/select': nothing,
    'texture/layout/add-next': nothing,
    'texture/layout/grid': ({ grid }) => ({ ...grid, x: 128, start: 5 }),
    'texture/layout/generate': () => noChange,
    'texture/layout/copy-to-low': () => ({ applied: 1, files: 2, failed: [], message: 'Copied' }),
  })
  await expect.element(page.getByText('SB_Icons.layout in /menu/hi/01_common.sblytbnd.dcx')).toBeVisible()
  await expect.element(page.getByText('4 cells, 512 x 256')).toBeVisible()
  await expect.element(page.getByText('TEXVIEW_Layout_Modified')).toBeVisible()
  await expect.element(page.getByText('2 are selected')).toBeVisible()
  await expect.element(page.getByText('Same: same_as_2.png')).toBeVisible()
  await expect.element(page.getByText('1 show it, 0 do not')).toBeVisible()
  await expect.element(page.getByText('EquipParamGoods 100 Flask')).toBeVisible()

  const name = page.getByRole('textbox', { name: 'TEXVIEW_Layout_Field_Name' })
  await name.fill('icon_7.png')
  await userEvent.keyboard('{Tab}')
  const x = page.getByRole('textbox', { name: 'TEXVIEW_Layout_Field_X' })
  await x.fill('72')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('texture/layout/change')).toEqual([
      { view: 0, cells: [2], change: { kind: 'Name', name: 'icon_7.png' } },
      { view: 0, cells: [2, 3], change: { kind: 'Number', field: 'x', value: 72 } },
    ]),
  )
  await page.getByRole('button', { name: /^TEXVIEW_Layout_Check_Overlap/ }).click()
  await vi.waitFor(() => expect(sent('texture/layout/select').at(-1)).toEqual({ view: 0, cells: [1, 4] }))
  await page.getByRole('button', { name: /^inside.png/ }).click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect(sent('texture/layout/select').at(-1)).toEqual({ view: 0, cells: [2, 3, 4] }))

  await expect.element(page.getByText('2 are missing: icon_1.png, inside.png')).toBeVisible()
  await page.getByRole('button', { name: 'TEXVIEW_Layout_Twin_Sync_Missing' }).click()
  await vi.waitFor(() => expect(sent('texture/layout/copy-to-low')).toEqual([{ view: 0, cells: [1, 4] }]))

  await page.getByRole('button', { name: 'KIT_Toggle_Section' }).nth(1).click()
  await page.getByRole('button', { name: 'TEXVIEW_Layout_Grid_From_Selected' }).click()
  await expect.element(page.getByRole('textbox', { name: 'TEXVIEW_Layout_Grid_Origin_X' })).toHaveValue('128')
  await page.getByRole('button', { name: 'TEXVIEW_Layout_Grid_Generate' }).click()
  await vi.waitFor(() => expect(sent('texture/layout/generate')).toMatchObject([{ grid: { x: 128, start: 5 } }]))
})

test('a sheet without a layout can get one', async () => {
  const { page, sent } = await setup(Layout, {
    'texture/layout/state': () => ({ sheet, layout: null, canCreate: true, docs: [3, 4] }),
    'texture/layout/create': () => noChange,
  })
  await page.getByRole('button', { name: 'TEXVIEW_Layout_Create' }).click()
  await vi.waitFor(() => expect(sent('texture/layout/create')).toEqual([{ view: 0 }]))
})

test('images become cells', async () => {
  const report = { applied: 1, files: 1, failed: [], message: 'Imported' }
  const { page, sent } = await setup(Transfer, {
    'texture/layout/state': () => withLayout([1]),
    'platform/pick-file': () => '/in/a.png',
    'platform/pick-files': () => ['/in/b.png'],
    'texture/layout/replace': () => report,
    'texture/layout/insert': () => report,
  })
  await page.getByRole('button', { name: 'TEXVIEW_TexImport_Replace_Cell', exact: true }).click()
  await vi.waitFor(() => expect(sent('texture/layout/replace')).toEqual([{ view: 0, path: '/in/a.png' }]))
  await page.getByRole('button', { name: 'TEXVIEW_TexImport_Insert_Cells' }).click()
  await vi.waitFor(() => expect(sent('texture/layout/insert')).toEqual([{ view: 0, files: ['/in/b.png'] }]))
})

test('places on a sheet', () => {
  expect(cellAt(cells, 90, 20)?.id).toBe(4)
  expect(cellAt(cells, 64, 0)?.id).toBe(2)
  expect(cellAt(cells, 128, 0)).toBeUndefined()
  expect([snapTo(11, 8), snapTo(12, 8), snapTo(-3, 1), snapTo(5, 0)]).toEqual([8, 16, -3, 5])
  const rect = { x: 10, y: 10, width: 10, height: 10 }
  expect(resized(rect, 0, 50, 5)).toEqual({ x: 19, y: 5, width: 1, height: 15 })
  expect(resized(rect, 2, 30, 0)).toEqual({ x: 10, y: 10, width: 20, height: 1 })
})

test('the zoom goes in steps of ten percent', () => {
  let zoom = 1
  for (let i = 0; i < 30; i++) zoom = zoomOut(zoom)
  expect(zoom).toBe(0.1)
  for (let i = 0; i < 9; i++) zoom = zoomIn(zoom)
  expect(zoom).toBe(1)
  for (let i = 0; i < 200; i++) zoom = zoomIn(zoom)
  expect(zoom).toBe(10)
  expect([1, 0.5, 0.3, 0.1].map((zoom) => levelFor(zoom, 3))).toEqual([0, 1, 1, 2])
})

test('no more is asked for than Rust gives', () => {
  const full = { width: 16384, height: 8192 }
  const screen = { full, levels: 1, level: null, zoom: 0.1, left: 0, top: 0, width: 1600, height: 800, dpr: 1 }
  const part = partOf(screen)
  expect([part.width, part.height]).toEqual([4096, 4096])
  const far = partOf({ ...screen, zoom: 1, left: 15000, top: 7600 })
  expect(far.x + far.width).toBe(full.width)
  expect(far.y + far.height).toBe(full.height)
  expect(far.shown).toEqual({ x: 15000, y: 7600, width: 1384, height: 592 })
  expect(toPixel(15, 15, 2, full)).toEqual({ x: 7, y: 7 })
  expect(toPixel(-1, 0, 2, full)).toBeUndefined()
})
