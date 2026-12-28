import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { toolId, toolsOf } from '$lib/shell/define'
import type {
  MapPartTransferPlan,
  MapPartTransferState,
  MapPiecePortPlan,
  MapTextureScan,
  MapTextureTransferState,
} from '../../../bindings/ed-maptools/asset_transfer'
import Panel from '../Panel.test.svelte'
import './panels'
import '../../maptools/transfer/panels'
import Piece from '../../maptools/transfer/Piece.svelte'
import AssetTransfer from './AssetTransfer.svelte'
import PortDialog from './PortDialog.svelte'

setTexts({
  MAP_PartTransfer_Transfer: 'Transfer {0} Parts',
  MAP_PartTransfer_Checked: 'Checked: {0} and {1}',
  MAP_PartTransfer_Confirm_Port_Row: '{0} -> {1} ({2})',
  MAP_PartTransfer_Texture_Summary: '{3} to copy into {4}',
  MAP_TextureTransfer_Add_Checked: 'Add Checked ({0})',
  MAP_TextureTransfer_Checked: '{0} of {1} checked.',
  MAP_TextureTransfer_Confirm: 'Copy {0} into {1}?',
  MAP_TextureTransfer_Stale: 'These are for {0}.',
  MAP_MapPiecePort_New_Name: '{0} is {1}',
  MAP_Transfer_Preview: 'Review model {0}',
})

const [A, B] = ['m30_00_00_00', 'm31_00_00_00']
const map = (name: string, doc: number) => ({
  name,
  alias: '',
  state: 'Open' as const,
  view: 0,
  open: { doc, root: doc * 10, unsaved: [], saveError: null },
})
const parts = (args: { parts: number[] }): MapPartTransferState => ({
  target: { map: 1, name: A, alias: 'Wall' },
  sameFolder: null,
  canPort: true,
  textures: 'Copy',
  pieces: 1,
  objects: 1,
  checkedPieces: args.parts.includes(20) ? 1 : 0,
  checkedObjects: args.parts.includes(21) ? 1 : 0,
})
const plan: MapPartTransferPlan = {
  source: B,
  target: A,
  sourceDoc: 2,
  targetDoc: 1,
  sourceVersion: 4,
  targetVersion: 6,
  parts: [20, 21],
  count: 2,
  isSameFolder: false,
  ports: [{ source: 'm31_a', target: 'm30_b', parts: 1 }],
  problems: ['odd: no'],
  skipped: 1,
}
const scan: MapTextureScan = {
  key: 'm30',
  targets: ['/map/m30/m30_0000.tpfbhd'],
  models: 1,
  used: 3,
  present: 1,
  own: 0,
  missing: [
    { name: 'tree', sources: ['/map/m31/a.tpfbhd', '/map/m32/b.tpfbhd'], texturePaths: ['x'], usedBy: ['m1'] },
    { name: 'wall', sources: ['/map/m31/a.tpfbhd'], texturePaths: ['y'], usedBy: ['m1'] },
  ],
  notFound: [{ name: 'light', texturePath: 'z', usedBy: ['m1'] }],
  problems: [],
}
const textures: MapTextureTransferState = {
  isSupported: true,
  map: { name: A, key: 'm30', binders: ['m30_0000.tpfbhd'], hasUnsaved: false },
}

const review = { map: A, binders: ['/map/m30/m30_0000.tpfbhd'], dirty: [] }
let project = 2200
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}, props = {}) {
  await screen.viewport(900, 1300)
  const lists = fakeLists({
    'map/part-transfer/parts': [
      { id: 20, cells: ['wall_a', 'm000500', 'piece'] },
      { id: 21, cells: ['box', 'o000100', 'object'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'settings/get': () => ({ MapEditor_PartTransfer_Copy_Textures: true, MapEditor_PartTransfer_Rename_Parts: true }),
    'settings/set': () => null,
    'map/maps': () => [map(A, 1), map(B, 2)],
    'map/part-transfer/state': parts,
    'map/part-transfer/find': () => [20, 21],
    'map/part-transfer/plan': () => plan,
    'map/part-transfer/scan': () => scan,
    'map/part-transfer/run': () => ({ text: 'Copied 2 parts', problems: ['odd: no'] }),
    'map/texture-transfer/state': () => textures,
    'map/texture-transfer/review': () => review,
    'map/texture-transfer/scan': () => scan,
    'map/texture-transfer/find': ({ names, search }: { names: string[]; search: string }) =>
      names.filter((name) => name.includes(search)),
    'map/texture-transfer/add': () => ({ text: 'Added 1 textures', errors: [] }),
    ...more,
  })
  const page = await render(Panel, { of, project: ++project, ...props })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  return { page, sent, button, mock }
}

async function pickSource(page: Awaited<ReturnType<typeof setup>>['page']) {
  await page.getByRole('combobox', { name: /^MAP_PartTransfer_Source_Header/ }).click()
  await page.getByRole('option', { name: B }).click()
}

test('one transfer window restores previous links and keeps explicit destination choices available', async () => {
  for (const id of ['map/asset-transfer', 'map/part-transfer', 'map/texture-transfer']) {
    expect(toolId(id)).toBe('map/asset-transfer')
  }
  expect(
    toolsOf('map').filter(([id]) => ['map/asset-transfer', 'map/part-transfer', 'map/texture-transfer'].includes(id)),
  ).toHaveLength(1)
  expect(toolId('map/piece-port')).toBe('map/piece-port')
  const { page, sent } = await setup(AssetTransfer, {
    'map/transfer/files': () => ({ game: 5, textures: true, maps: [A, B], pieces: true }),
    'map/transfer/parts': () => ({
      maps: [
        { id: 1, name: A, version: 2, active: true },
        { id: 2, name: B, version: 4, active: false },
      ],
      rows: [],
      matching: [],
      selected: [],
      selected_pieces: [],
    }),
  })
  await expect.element(page.getByText(`${A} - Wall`)).toBeInTheDocument()
  const mode = page.getByRole('checkbox', { name: 'MAP_Transfer_PickDestination' })
  await mode.click()
  await vi.waitFor(() =>
    expect(sent('map/transfer/parts')).toContainEqual(expect.objectContaining({ source: 2, for_texture_scan: false })),
  )
  await page.getByRole('tab', { name: 'MAP_ToolWindow_Tab_Textures' }).click()
  await vi.waitFor(() =>
    expect(sent('map/transfer/parts')).toContainEqual(expect.objectContaining({ source: 1, for_texture_scan: true })),
  )
  await mode.click()
  await page.getByRole('tab', { name: 'MAP_ToolWindow_Tab_Parts' }).click()
  await expect.element(page.getByText(`${A} - Wall`)).toBeInTheDocument()
})

test('changing the map clears the selected piece even if the new folder has the same stem', async () => {
  // This map shares B's model folder. Going back from review must restore the map we picked.
  const submap = 'm31_00_01_00'
  const { page, button, sent } = await setup(Piece, {
    'map/transfer/files': () => ({ game: 5, textures: false, maps: [A, submap], pieces: true }),
    'map/transfer/parts': () => ({
      maps: [{ id: 1, name: A, version: 2, active: true }],
      rows: [],
      matching: [],
      selected: [],
      selected_pieces: [],
    }),
    'preview/browser/maps': () => [A, submap].map((map) => ({ map, alias: '' })),
    'preview/browser/models': ({ map }) => [
      { id: 'm000500', modelName: 'm000500', tags: [], alias: '', assetMapId: map === submap ? B : map },
    ],
    'map/transfer/plan': (request) => ({
      request,
      source_path: request.source_map + '/m000500.mapbnd.dcx',
      target_path: A + '/m000502.mapbnd.dcx',
      asset_map: A,
      target_stem: 'm000502',
      model: 'm000502',
    }),
  })
  const review = page.getByRole('button', { name: /^Review model/ })
  const source = page.getByRole('combobox', { name: /^PREVIEW_Browser_Map/ })
  const number = page.getByRole('textbox', { name: 'MAP_MapPiecePort_ID_Header' })
  const piece = button('m000500')
  await piece.click()
  await expect.element(review).toBeEnabled()
  await number.fill('000777')
  await source.click()
  await screen.getByRole('option', { name: submap }).click()
  await expect.element(source).toMatchTextContent(submap)
  await expect.element(piece).toHaveAttribute('aria-pressed', 'false')
  await expect.element(review).toBeDisabled()
  await expect.element(number).toHaveValue('')
  expect(sent('map/transfer/plan')).toEqual([])
  await piece.click()
  await review.click()
  await expect.element(page.getByText(B + '/m000500.mapbnd.dcx')).toBeVisible()
  expect(sent('map/transfer/plan')).toEqual([{ source_map: B, stem: 'm000500', target: A, number: null }])
  await button('MAP_Transfer_Back').click()
  await expect.element(source).toMatchTextContent(submap)
  await expect.element(piece).toHaveAttribute('aria-pressed', 'true')
})

test('checked parts are transferred with the textures that a scan found', async () => {
  const { page, sent, button } = await setup(AssetTransfer)
  await expect.element(page.getByText(`${A} - Wall`)).toBeInTheDocument()
  await pickSource(page)
  await page.getByRole('checkbox', { name: 'MAP_PartTransfer_Move_To_Orb', exact: true }).click()
  expect(sent('settings/set')).toEqual([{ values: { MapEditor_PartTransfer_Move_To_Orb: true } }])
  await page.getByRole('checkbox', { name: 'wall_a' }).click()
  await expect.element(page.getByText('Checked: 1 and 0')).toBeInTheDocument()
  await button('MAP_PartTransfer_Check_Shown').click()
  await button('Transfer 2 Parts').click()
  const dialog = page.getByRole('dialog')
  await expect.element(dialog.getByText('m31_a -> m30_b (1)')).toBeInTheDocument()
  await expect.element(dialog.getByText('odd: no')).toBeInTheDocument()
  await expect.element(dialog.getByText('2 to copy into m30_0000.tpfbhd')).toBeInTheDocument()
  await dialog.getByRole('button', { name: 'MAP_PartTransfer_Confirm_Transfer' }).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Copied 2 parts')
  const source = '/map/m31/a.tpfbhd'
  const found = [
    { name: 'tree', source },
    { name: 'wall', source },
  ]
  expect(sent('map/part-transfer/run')).toEqual([
    { view: 0, source: 2, parts: [20, 21], plan, review, textures: { kind: 'Found', textures: found, notFound: 1 } },
  ])
})

test('part transfer asks again about unsaved texture edits and uses only the accepted revision', async () => {
  let version = 8
  const current = () => ({ ...review, dirty: [{ path: '/map/m30/m30_0000.tpfbhd', doc: 7, version }] })
  const { page, sent, button } = await setup(AssetTransfer, { 'map/texture-transfer/review': current })
  await pickSource(page)
  await button('MAP_PartTransfer_Check_Shown').click()
  async function transfer() {
    await button('Transfer 2 Parts').click()
    await button('MAP_PartTransfer_Confirm_Transfer').click()
    await expect.element(page.getByText('/map/m30/m30_0000.tpfbhd', { exact: false })).toBeInTheDocument()
  }
  await transfer()
  await button('INTERFACE_Message_Box_Cancel').click()
  expect(sent('map/part-transfer/run')).toEqual([])
  version++
  await transfer()
  await button('MAP_TextureTransfer_Confirm_Add').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Copied 2 parts')
  expect(sent('map/texture-transfer/review')).toEqual([A, A])
  expect(sent('map/part-transfer/run')).toMatchObject([{ review: current() }])
})

test('without textures none are copied, and Cancel does nothing', async () => {
  const { page, sent, button } = await setup(AssetTransfer)
  await pickSource(page)
  await button('MAP_PartTransfer_Check_Selected').click()
  expect(sent('map/part-transfer/find')).toEqual([{ source: 2, search: '', exact: false, selected: 0 }])
  await button('Transfer 2 Parts').click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('map/part-transfer/run')).toEqual([])
  await button('Transfer 2 Parts').click()
  await dialog.getByRole('checkbox', { name: 'MAP_PartTransfer_Copy_Textures' }).click()
  await dialog.getByRole('button', { name: 'MAP_PartTransfer_Confirm_Transfer' }).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Copied 2 parts')
  expect(sent('map/part-transfer/run')).toMatchObject([{ textures: { kind: 'None' } }])
  expect(sent('map/texture-transfer/review')).toEqual([])
})

test('games that share their textures have only parts', async () => {
  const { page } = await setup(AssetTransfer, {
    'map/part-transfer/state': (args: { parts: number[] }) => ({ ...parts(args), textures: 'Shared', canPort: false }),
    'map/texture-transfer/state': () => ({ isSupported: false, map: null }),
  })
  await pickSource(page)
  await expect.element(page.getByText('MAP_PartTransfer_Textures_Global')).toBeInTheDocument()
  await expect.element(page.getByText('MAP_PartTransfer_No_Map_Pieces')).toBeInTheDocument()
  await expect.element(page.getByRole('checkbox', { name: 'wall_a' })).toBeDisabled()
  await expect.element(page.getByRole('tab', { name: 'MAP_ToolWindow_Tab_Textures' })).not.toBeInTheDocument()
})

test('missing textures are searched, chosen and copied', async () => {
  const { page, sent, button } = await setup(AssetTransfer)
  await page.getByRole('tab', { name: 'MAP_ToolWindow_Tab_Textures' }).click()
  await button('MAP_TextureTransfer_Scan').click()
  await expect.element(page.getByText('2 of 2 checked.')).toBeInTheDocument()
  await page.getByRole('textbox', { name: 'MAP_TextureTransfer_Missing_Header' }).fill('wal')
  await vi.waitFor(() => expect(page.getByRole('checkbox', { name: 'tree' }).query()).toBeNull())
  // Only those that are shown
  await button('MAP_TextureTransfer_Check_None').click()
  await expect.element(page.getByText('1 of 2 checked.')).toBeInTheDocument()
  await page.getByRole('textbox', { name: 'MAP_TextureTransfer_Missing_Header' }).fill('')
  await page.getByRole('combobox', { name: /^tree/ }).click()
  await page.getByRole('option', { name: 'b.tpfbhd' }).click()
  await button('Add Checked (1)').click()
  await expect.element(page.getByText(`Copy 1 into ${A}?`)).toBeInTheDocument()
  await button('MAP_TextureTransfer_Confirm_Add').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Added 1 textures')
  const chosen = [{ name: 'tree', source: '/map/m32/b.tpfbhd' }]
  expect(sent('map/texture-transfer/add')).toEqual([{ map: A, review, textures: chosen }])
  // It looks again for what is missing
  await vi.waitFor(() => expect(sent('map/texture-transfer/scan')).toHaveLength(2))
  await expect.element(page.getByText('2 of 2 checked.')).toBeInTheDocument()
})

test('the result of another map is marked, and a failure is shown', async () => {
  let name = A
  const error = new ApiError({ code: 'Refused', message: 'no parts', details: null })
  const { page, button, mock } = await setup(AssetTransfer, {
    'map/texture-transfer/state': () => ({ ...textures, map: { ...textures.map!, name } }),
    'map/texture-transfer/scan': () => {
      if (name === B) throw error
      return scan
    },
  })
  await page.getByRole('tab', { name: 'MAP_ToolWindow_Tab_Textures' }).click()
  await button('MAP_TextureTransfer_Scan').click()
  await expect.element(page.getByText('2 of 2 checked.')).toBeInTheDocument()
  name = B
  mock.emit({ kind: 'view-changed', project, editor: 'map', view: 0, change: 'Selection' })
  await expect.element(page.getByText(`These are for ${A}.`)).toBeInTheDocument()
  await button('MAP_TextureTransfer_Scan').click()
  await expect.element(page.getByText('no parts')).toBeInTheDocument()
})

test('a map piece gets the number that is typed', async () => {
  const ondone = vi.fn()
  const onclose = vi.fn()
  const answer = ({ number }: { number: string | null }): MapPiecePortPlan => ({
    number: number ?? '000506',
    file: `m30_${number ?? '000506'}`,
    modelName: `m${number ?? '000506'}`,
    problem: number === '1' ? 'Too short' : null,
    textures: 'Copy',
  })
  const report = { modelName: 'm000777', text: 'Ported', problems: [] }
  const selection = { view: 2, instance: 5, target: 7, versions: [[7, 4]], selection: [11, 12] }
  const { page, sent } = await setup(
    PortDialog as unknown as Component<Record<string, never>>,
    { 'map/piece-port/plan': answer, 'map/piece-port/scan': () => scan, 'map/piece-port/run': () => report },
    { folder: B, piece: 'm31_a', map: A, selection, ondone, onclose },
  )
  await expect.element(page.getByText('m30_000506 is m000506')).toBeInTheDocument()
  const field = page.getByRole('textbox')
  const port = page.getByRole('button', { name: 'MAP_MapPiecePort_Confirm' })
  await field.fill('1')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('Too short')).toBeInTheDocument()
  await expect.element(port).toHaveAttribute('aria-disabled', 'true')
  await field.fill('000777')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('m30_000777 is m000777')).toBeInTheDocument()
  await port.click()
  await vi.waitFor(() => expect(onclose).toHaveBeenCalled())
  expect(ondone).toHaveBeenCalledWith(report)
  expect(sent('map/piece-port/run')).toMatchObject([
    { number: '000777', map: A, selection, review, textures: { kind: 'Found' } },
  ])
})

test('porting waits for the edited number and cannot use an earlier answer after a failed check', async () => {
  let reject!: (reason: unknown) => void
  const pending = new Promise<MapPiecePortPlan>((_, fail) => (reject = fail))
  const ondone = vi.fn()
  const { page, sent, button } = await setup(
    PortDialog as unknown as Component<Record<string, never>>,
    {
      'map/piece-port/plan': ({ number }) => {
        if (number === '000777') return pending
        const id = number ?? '000506'
        return { number: id, file: `m30_${id}`, modelName: `m${id}`, problem: null, textures: 'Shared' }
      },
      'map/piece-port/run': () => ({ modelName: 'm000778', text: 'Ported', problems: [] }),
    },
    { folder: B, piece: 'm31_a', map: A, ondone, onclose: vi.fn() },
  )
  const old = page.getByText('m30_000506 is m000506')
  await expect.element(old).toBeInTheDocument()
  const field = page.getByRole('textbox')
  const port = button('MAP_MapPiecePort_Confirm')
  await field.fill('000777')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(sent('map/piece-port/plan')).toContainEqual(expect.objectContaining({ number: '000777' })),
  )
  await expect.element(port).toHaveAttribute('aria-disabled', 'true')
  await expect.element(old).not.toBeInTheDocument()
  reject(new ApiError({ code: 'Conflict', message: 'Cannot check this number', details: null }))
  await expect.element(page.getByText('Cannot check this number')).toBeInTheDocument()
  await expect.element(port).toHaveAttribute('aria-disabled', 'true')
  await expect.element(old).not.toBeInTheDocument()
  expect(sent('map/piece-port/run')).toHaveLength(0)

  await field.fill('000778')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('m30_000778 is m000778')).toBeInTheDocument()
  await port.click()
  await vi.waitFor(() => expect(ondone).toHaveBeenCalledOnce())
  expect(sent('map/piece-port/run')).toMatchObject([{ number: '000778' }])
})
