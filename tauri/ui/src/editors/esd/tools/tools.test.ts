import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EsdSearchState } from '../../../bindings/ed-esd/tools'
import { handlers } from '../testing'
import Tool from './Tool.test.svelte'

setTexts({
  ESD_SearchTool_Done: '{0} in {1} files',
  ESD_CalledByTool_Callers_Header: 'Uses of {0} ({1})',
  ESD_Command_Call: 'Run {0}',
  ESD_Properties_Not_An_Int: '{0} is no number',
})

let project = 0
async function setup(which: 'search' | 'callers' | 'palette', more: MockHandlers = {}) {
  // What is in the forms stays with the project
  project += 1
  const found = [{ id: 1, cells: ['m30 / t300000', 'State 0: SetFlag(71)'] }]
  const lists = fakeLists({ 'esd/search': found, 'esd/callers': found })
  const mock = mockBackend({ ...lists.handlers, ...handlers, ...more })
  const page = await render(Tool, { which, project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent }
}

const last: EsdSearchState = { run: 5, value: '71', found: 1, files: 3 }

test('a value is searched for', async () => {
  let state: EsdSearchState | null = null
  const { page, sent } = await setup('search', {
    'esd/search/state': () => state,
    'esd/search/run': () => (state = last),
  })
  const value = page.getByRole('textbox', { name: 'ESD_SearchTool_Value_Header' })
  await value.fill('door')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('door is no number')).toBeVisible()
  expect(sent('esd/search/run')).toEqual([])
  await value.fill('71')
  await page.getByRole('checkbox', { name: 'ESD_SearchTool_All_Files' }).click()
  await page.getByRole('button', { name: 'ESD_SearchTool_Search', exact: true }).click()
  await expect.element(page.getByText('1 in 3 files')).toBeVisible()
  expect(sent('esd/search/run')).toEqual([{ view: 0, value: '71', flagsOnly: true, allFiles: false }])
  await expect.element(page.getByText('State 0: SetFlag(71)')).toBeVisible()
})

test('a search that a link asks for', async () => {
  const { page, sent } = await setup('search', {
    'esd/search/asked': () => '71',
    'esd/search/take': () => '71',
    'esd/search/state': () => last,
    'esd/search/run': () => last,
  })
  await expect.element(page.getByRole('textbox', { name: 'ESD_SearchTool_Value_Header' })).toHaveValue('71')
  await vi.waitFor(() =>
    expect(sent('esd/search/run')).toEqual([{ view: 0, value: '71', flagsOnly: true, allFiles: true }]),
  )
})

test('what runs a machine', async () => {
  const callers = { version: 1, machine: 'x0', isSub: true, found: 1 }
  const { page } = await setup('callers', { 'esd/callers': () => callers })
  await expect.element(page.getByText('Uses of x0 (1)')).toBeVisible()
  await expect.element(page.getByText('State 0: SetFlag(71)')).toBeVisible()
})

test('blocks of the palette are put into the machine', async () => {
  const { page, sent } = await setup('palette')
  await page.getByRole('textbox', { name: 'ESD_PaletteTool_Header' }).fill('flag')
  const command = page.getByRole('button', { name: 'SetFlag 1:11' })
  await command.dblClick()
  const known = { kind: 'Known', bank: 1, id: 11 }
  const added = { view: 0, block: null, edit: { kind: 'AddCommand', command: known, place: 'Behind' } }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([added]))
  // On a block, and on a part of a test
  const blocks = page.getByRole('listbox', { name: 'ESD_States_Header' })
  await userEvent.dragAndDrop(command, blocks.getByText('Run x0'))
  const before = { kind: 'AddCommand', command: known, place: 'Before' }
  await vi.waitFor(() =>
    expect(sent('esd/block/edit')[1]).toEqual({ view: 0, block: { block: 13, state: '0' }, edit: before }),
  )
  await userEvent.dragAndDrop(page.getByRole('button', { name: 'GetFlag f15' }), blocks.getByText('1', { exact: true }))
  const put = { kind: 'PutExpression', arg: null, path: [1], expression: { kind: 'Function', id: 15 } }
  await vi.waitFor(() =>
    expect(sent('esd/block/edit')[2]).toEqual({ view: 0, block: { block: 12, state: '0' }, edit: put }),
  )
})
