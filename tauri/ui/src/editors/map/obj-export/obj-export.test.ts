import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { toolId, toolsOf } from '$lib/shell/define'
import Panel from '../Panel.test.svelte'
import './panels'
import '../../maptools/extraction/panels'
import ObjExport from './ObjExport.svelte'

setTexts({ MAP_MapExtraction_Selection_Count: '{0} selected.' })

let project = 2100
async function setup(more: MockHandlers = {}, selected = 2) {
  await screen.viewport(900, 1200)
  const mock = mockBackend({
    'settings/get': () => ({
      MapEditor_MapExtraction_IncludeTextures: true,
      MapEditor_MapExtraction_OutputDirectory: 'C:\\Old',
    }),
    'settings/set': () => null,
    'map/extract/selection': () => ({ objects: [7, 8].slice(0, selected), path: 'C:\\Old\\castle.obj' }),
    'map/extract/export': ({ path }) => ({
      path,
      parts: 2,
      textures: 0,
      text: 'Exported 2 objects\n1 warnings:',
      warnings: ['It has no texture'],
    }),
    ...more,
  })
  const page = await render(Panel, { of: ObjExport, project: ++project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { page, sent, button: (name: string) => page.getByRole('button', { name, exact: true }) }
}

test('the old and new tool links open a single Map Extraction entry', () => {
  expect(toolId('map/extraction')).toBe('map/extraction')
  expect(toolId('map/obj-export')).toBe('map/extraction')
  expect(toolsOf('map').filter(([, tool]) => tool.title === 'MAP_MapExtraction_Header')).toHaveLength(1)
})

test('the options are settings', async () => {
  const { page, sent, button } = await setup({
    'platform/pick-folder': () => 'C:\\Out',
    'platform/open-folder': () => null,
  })
  await button('MAP_MapExtraction_Set_Output').click()
  const saved = () => sent('settings/set').map((args) => (args as { values: unknown }).values)
  await expect.poll(saved).toEqual([{ MapEditor_MapExtraction_OutputDirectory: 'C:\\Out' }])
  await button('MAP_MapExtraction_Open_Output').click()
  await expect.poll(() => sent('platform/open-folder')).toEqual(['C:\\Old'])

  await page.getByRole('textbox', { name: 'MAP_MapExtraction_File_Name_Header' }).fill('castle')
  await userEvent.keyboard('{Tab}')
  const maps = page.getByRole('checkbox', { name: 'MAP_MapExtraction_Include_Material_Maps' })
  await maps.click()
  await page.getByRole('checkbox', { name: 'MAP_MapExtraction_Include_Textures' }).click()
  await page.getByRole('checkbox', { name: 'MAP_MapExtraction_Mirror_X' }).click()
  expect(saved().slice(1)).toEqual([
    { MapEditor_MapExtraction_FileName: 'castle' },
    { MapEditor_MapExtraction_IncludeMaterialMaps: true },
    { MapEditor_MapExtraction_IncludeTextures: false },
    { MapEditor_MapExtraction_MirrorX: true },
  ])
})

test('the selection is written, and what was left out is listed', async () => {
  const { page, sent, button } = await setup()
  await expect.element(page.getByText('2 selected.')).toBeInTheDocument()
  await button('MAP_MapExtraction_Export').click()
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_Extract_New' }).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Exported 2 objects 1 warnings:')
  await expect.element(page.getByText('It has no texture')).toBeInTheDocument()
  expect(sent('map/extract/export')).toEqual([
    { view: 0, objects: [7, 8], path: 'C:\\Old\\castle.obj', replace: false },
  ])
})

test('only the explicit replace choice permits overwrites', async () => {
  const { sent, button } = await setup()
  await button('MAP_MapExtraction_Export').click()
  const dialog = screen.getByRole('dialog')
  await dialog.getByRole('button', { name: 'MAP_MapExtraction_Cancel' }).click()
  expect(sent('map/extract/export')).toEqual([])
  await button('MAP_MapExtraction_Export').click()
  await dialog.getByRole('button', { name: 'MAP_Extract_Replace' }).click()
  await expect
    .poll(() => sent('map/extract/export'))
    .toEqual([{ view: 0, objects: [7, 8], path: 'C:\\Old\\castle.obj', replace: true }])
})

test('it says why nothing was written', async () => {
  const error = new ApiError({ code: 'Refused', message: 'set a folder', details: null })
  const { page, button } = await setup({
    'map/extract/export': () => {
      throw error
    },
  })
  await button('MAP_MapExtraction_Export').click()
  await screen.getByRole('dialog').getByRole('button', { name: 'MAP_Extract_New' }).click()
  await expect.element(page.getByText('set a folder')).toBeInTheDocument()
})

test('without a selection there is nothing to write', async () => {
  const { page, button } = await setup({}, 0)
  await expect.element(page.getByText('MAP_MapExtraction_Selection_None')).toBeInTheDocument()
  await expect.element(button('MAP_MapExtraction_Export')).toBeDisabled()
})
