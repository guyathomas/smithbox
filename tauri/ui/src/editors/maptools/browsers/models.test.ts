import { expect, test } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { PieceFolder, Stamp } from '../../../bindings/ed-maptools/browsers'
import Panel from '../../map/Panel.test.svelte'
import Models from './Models.svelte'

const target = 'm30_00_01_00'
const home = 'm30_00_00_00'
const other = 'm31_00_00_00'
const stamp: Stamp = { view: 0, instance: 2, target: 1, versions: [[1, 4]], selection: [7] }

async function open(folders: PieceFolder[], prompt: boolean) {
  await page.viewport(960, 920)
  setTexts({
    PREVIEW_Browser_Map: 'Map',
    MAP_MapPiecePort_Source_Own: '{0} (this map)',
    MAP_MapPiecePort_Prompt_Title: 'Port Map Piece',
    MAP_MapPiecePort_Copy_Textures: 'Copy textures',
    MAP_MapPiecePort_Confirm: 'Port',
  })
  const mock = mockBackend({
    'settings/get': () => ({
      MapEditor_Model_Selector_Show_Other_Maps: true,
      MapEditor_Model_Selector_Prompt_Map_Piece_Port: prompt,
      MapEditor_Model_Selector_Port_Textures: false,
    }),
    'map/variant/supported': () => false,
    'map/transfer/files': () => ({ game: 5, textures: true, maps: [target], pieces: true }),
    'map/transfer/parts': () => ({ maps: [], rows: [], matching: [], selected: [], selected_pieces: [] }),
    'map/browser/models': () => ({
      stamp,
      map: target,
      folder: home,
      create: false,
      categories: ['MapPiece'],
      matching: [7],
      update_number: false,
      collisions: [],
    }),
    'map/browser/piece-folders': () => folders,
    'preview/browser/models': ({ map }) =>
      ['000500', '000501'].map((number) => ({
        id: map + '_' + number,
        modelName: 'm' + number,
        alias: '',
        tags: [],
        assetMapId: map,
      })),
    'map/browser/choose': ({ id }) => ({ created: null, changed: 1, model: id }),
    'map/piece-port/plan': () => ({
      number: '000502',
      file: home + '_000502',
      modelName: 'm000502',
      problem: null,
      textures: 'Copy',
    }),
    'map/piece-port/scan': () => ({
      key: 'm30',
      targets: ['/map/m30/m30_0000.tpfbhd'],
      models: 1,
      used: 1,
      present: 0,
      own: 0,
      missing: [{ name: 'tree', sources: ['/map/m31/m31_0000.tpfbhd'], texturePaths: ['x'], usedBy: ['m000500'] }],
      notFound: [],
      problems: [],
    }),
    'map/piece-port/run': () => ({ modelName: 'm000502', text: 'Ported', problems: [] }),
  })
  await render(Panel, { of: Models, project: 1 })
  const sent = (command: string) => mock.calls.filter(({ name }) => name === command).map(({ args }) => args)
  return { sent, picker: page.getByRole('combobox', { name: /^Map:/ }) }
}

const model = (name: string) => page.getByRole('button', { name, exact: true })

test('the DS3 picker puts the shared home folder first and ports only a foreign piece on activation', async () => {
  const { sent, picker } = await open(
    [
      { map: 'm29_00_00_00', alias: '' },
      { map: home, alias: 'Castle' },
      { map: other, alias: 'Village' },
    ],
    true,
  )
  await expect.element(picker).toMatchTextContent(home + ' · Castle (this map)')
  await picker.click()
  const options = page.getByRole('option')
  await expect.element(options).toHaveLength(3)
  await expect.element(options.first()).toMatchTextContent(home + ' · Castle (this map)')
  await options.first().click()
  expect(sent('preview/browser/maps')).toEqual([])

  await model('m000500').click()
  await userEvent.keyboard('{ArrowDown}')
  await expect
    .poll(() => sent('map/browser/choose'))
    .toEqual([{ stamp, category: 'MapPiece', id: home + '_000501', source: home }])
  await picker.click()
  await page.getByRole('option', { name: /m31_00_00_00 · Village/ }).click()
  await expect.element(model('m000501')).toHaveAttribute('aria-pressed', 'false')
  await model('m000500').click()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(model('m000501')).toHaveAttribute('aria-pressed', 'true')
  expect(sent('map/browser/choose')).toHaveLength(1)
  expect(sent('map/piece-port/plan')).toEqual([])
  await model('m000500').dblClick()
  const dialog = page.getByRole('dialog', { name: 'Port Map Piece' })
  await expect.element(dialog).toBeVisible()
  await expect
    .poll(() => sent('map/piece-port/plan').at(-1))
    .toEqual({
      folder: other,
      piece: other + '_000500',
      map: target,
      number: null,
      selection: stamp,
    })
  const copyTextures = dialog.getByRole('checkbox', { name: 'Copy textures' })
  await expect.element(copyTextures).toBeVisible()
  await expect.element(copyTextures).not.toBeChecked()
  await dialog.getByRole('button', { name: 'Port', exact: true }).click()
  await expect
    .poll(() => sent('map/piece-port/run'))
    .toEqual([
      {
        folder: other,
        piece: other + '_000500',
        map: target,
        number: '000502',
        selection: stamp,
        textures: { kind: 'None' },
      },
    ])
  expect(sent('map/texture-transfer/review')).toEqual([])
})

test('an empty home folder stays available and disabling the port prompt swaps the model directly', async () => {
  const { sent, picker } = await open([{ map: other, alias: 'Village' }], false)
  await expect.element(picker).toMatchTextContent(home + ' (this map)')
  await picker.click()
  await expect.element(page.getByRole('option')).toHaveLength(2)
  await page.getByRole('option', { name: /Village/ }).click()
  await model('m000500').dblClick()
  await expect
    .poll(() => sent('map/browser/choose'))
    .toEqual([{ stamp, category: 'MapPiece', id: other + '_000500', source: other }])
  expect(sent('map/piece-port/plan')).toEqual([])
})
