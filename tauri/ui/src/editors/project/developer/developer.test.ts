import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { DeveloperReport } from '../../../bindings/ed-tools/developer'
import Panel from './Panel.svelte'
import Params from './Params.svelte'
import Resources from './Resources.svelte'
import { Worker } from './worker.svelte'

setTexts({
  DEV_Window_Developer_Panel: 'Developer panel',
  DEV_PNL_Tab_Script: 'Script',
  DEV_PNL_Tab_World_Map_Generator: 'Layout',
  DEV_PNL_Tab_Validators: 'Validate',
  DEV_PNL_Header_Validator_Type: 'Validation type',
  DEV_Tool_Validate_For_BP: 'Round trip',
  DEV_Write_Comparisons: 'Write comparisons',
  DEV_Tool_Action_Clear_Tracked_Consumption: 'Clear tracked names',
  DEV_Previous: 'Back',
  DEV_Next: 'Next',
  DEV_KIT_Window_Name: 'Developer Kit',
  DEV_KIT_Action_Generate_Projects: 'Generate sources',
  DEV_KIT_Action_Select: 'Choose path',
  DEV_Tool_Checkbox_Generate_DLC_Map: 'DLC',
  DEV_Tool_Action_Generate_Map: 'Build layout',
  DEV_Tool_Header_Output_Folder: 'Output folder',
  DEV_Tool_Action_Generate_File_Dictionary: 'Generate dictionary',
  DEV_Overwrite: 'Replace exports',
  DEV_Summary: 'Checked {0}, changed {1}, output {2}, notes {3}',
  DEV_Tool_Display_Size_Diffs_Only: 'Size changes only',
  DEV_Action_Validate: 'Validate dictionary',
  DEV_Release: 'Close sources',
  DEV_Source_Changed: 'Reopen games.',
  PROJECT_Tools_No_Selected_Project: 'Select a project',
  PROJECT_Enum_ProjectType_ER: 'Elden Ring',
  KIT_Cancel: 'Cancel',
  BOX_Cancel: 'Cancel',
})

const button = (name: string) => page.getByRole('button', { name, exact: true })
const choose = async (value: string) => {
  await page.getByRole('combobox', { name: /^Developer panel/ }).click()
  await page.getByRole('option', { name: value, exact: true }).click()
}
const result: DeveloperReport = {
  checked: 3,
  changed: 2,
  outputs: ['/out/layout_export.txt'],
  clipboard: null,
  issues: [
    { name: 'bytes', bytes: [7, 7], detail: '' },
    { name: 'longer', bytes: [3, 4], detail: '' },
    { name: 'unreadable', bytes: null, detail: 'Cannot parse the file' },
  ],
}

async function setup(handlers: MockHandlers = {}) {
  await page.viewport(930, 715)
  const backend = mockBackend({
    'settings/get': () => ({
      Developer_Enable_Tools: true,
      DEVKIT_DataPath_OutputFolder: '/out',
      DEVKIT_DataPath_ER: '/game',
      DEVKIT_DisplayDataSources: false,
    }),
    'settings/set': () => null,
    'developer/generate': () => result,
    ...handlers,
  })
  await render(Panel)
  return backend
}

test('standalone generators keep replacement opt-in and preserve parser errors in the size filter', async () => {
  const backend = await setup()
  await choose('Layout')
  await page.getByRole('checkbox', { name: 'DLC' }).click()
  await button('Build layout').click()
  await expect.element(page.getByText('Checked 3, changed 2, output 1, notes 3')).toBeVisible()
  expect(backend.calls.find((c) => c.name === 'developer/generate')?.args).toEqual({
    kind: 'DlcLayout',
    source: '',
    destination: { folder: '/out', overwrite: false },
  })
  await expect.element(page.getByText('bytes', { exact: true })).toBeVisible()
  await page.getByRole('checkbox', { name: 'Size changes only' }).click()
  await expect.element(page.getByText('bytes', { exact: true })).not.toBeInTheDocument()
  await expect.element(page.getByText('longer')).toBeVisible()
  await expect.element(page.getByText('Cannot parse the file')).toBeVisible()
  await page.getByRole('checkbox', { name: 'Replace exports' }).click()
  await button('Build layout').click()
  await expect.poll(() => backend.calls.filter((c) => c.name === 'developer/generate').length).toBe(2)
  expect(backend.calls.filter((c) => c.name === 'developer/generate').at(-1)?.args).toMatchObject({
    destination: { overwrite: true },
  })
})

test('source exports carry the opened revision and stale games cannot be targeted', async () => {
  let revision = 0
  const backend = await setup({
    'developer/kit': () => ({
      revision,
      sources: [{ game: 8, key: 'ER', entries: revision ? 42 : null, stale: revision === 2 }],
    }),
    'developer/kit/open': () => {
      revision++
      return result
    },
    'developer/kit/export': () => result,
    'developer/kit/close': () => {
      revision = 0
      return null
    },
  })
  await choose('Developer Kit')
  await expect.element(button('Generate sources')).not.toHaveAttribute('aria-disabled', 'true')
  await button('Generate sources').click()
  await expect.element(button('Validate dictionary')).toBeVisible()
  await button('Validate dictionary').click()
  await expect
    .poll(() => backend.calls.find((c) => c.name === 'developer/kit/export')?.args)
    .toEqual({
      kind: 'Validate',
      game: 8,
      revision: 1,
      destination: { folder: '/out', overwrite: false },
    })
  await button('Generate sources').click()
  await expect.element(page.getByText('Reopen games.')).toBeVisible()
  await expect.element(button('Validate dictionary')).not.toBeInTheDocument()
  await button('Close sources').click()
  await expect.poll(() => revision).toBe(0)
})

test('the normal project is optional until a project tool is selected', async () => {
  const backend = await setup()
  await choose('Validate')
  await expect.element(page.getByText('Select a project')).toBeVisible()
  expect(backend.calls.some((c) => c.project != null)).toBe(false)
})

test('a native picker returning after switching tabs cannot change the output folder', async () => {
  let accept!: (path: string) => void
  const pending = new Promise<string>((resolve) => (accept = resolve))
  const backend = await setup({ 'platform/pick-folder': () => pending })
  await choose('Layout')
  await button('Choose path').click()
  await expect.poll(() => backend.calls.some((c) => c.name === 'platform/pick-folder')).toBe(true)
  await choose('Script')
  accept('/old-picker')
  await choose('Layout')
  await button('Build layout').click()
  await expect
    .poll(() => backend.calls.find((c) => c.name === 'developer/generate')?.args)
    .toMatchObject({
      destination: { folder: '/out' },
    })
  expect(backend.calls.some((c) => c.name === 'settings/set')).toBe(false)
})

test('validation writes copies only when selected and routes the command to the active project', async () => {
  const backend = mockBackend({ 'developer/validate': () => result })
  const job = new Worker()
  await render(Params, { api: projectApi(7), job, wiki: false })
  await page.getByRole('combobox', { name: /^Validation type/ }).click()
  await page.getByRole('option', { name: 'MSB' }).click()
  await button('Round trip').click()
  await expect.poll(() => job.running).toBe(false)
  await page.getByRole('checkbox', { name: 'Write comparisons' }).click()
  await button('Round trip').click()
  await expect.poll(() => job.round).toBe(2)
  const calls = backend.calls.filter((c) => c.name === 'developer/validate')
  expect(calls.map((c) => [c.project, c.args])).toEqual([
    [7, { kind: 'Msb', copies: false }],
    [7, { kind: 'Msb', copies: true }],
  ])
  expect(job.result).toEqual(result)
})

test('resource pages track meshes and textures independently and reset when cleared', async () => {
  let cleared = false
  const backend = mockBackend({
    'developer/resources': ({ meshes }) => ({
      active: true,
      loading: false,
      current: null,
      session: null,
      peak: 16,
      reserved: 0,
      meshes: { names: cleared ? [] : ['mesh-' + meshes], bytes: cleared ? 0 : 64, count: cleared ? 0 : 43 },
      textures: { names: cleared ? [] : ['texture'], bytes: cleared ? 0 : 16, count: cleared ? 0 : 1 },
    }),
    'developer/resources/clear': () => {
      cleared = true
      return null
    },
  })
  await render(Resources, { api: projectApi(5) })
  await expect.element(page.getByText('mesh-0')).toBeVisible()
  await button('Next').click()
  await expect.element(page.getByText('mesh-40')).toBeVisible()
  await expect.element(page.getByText('texture', { exact: true })).toBeVisible()
  await button('Clear tracked names').click()
  await expect.element(page.getByText('mesh-40')).not.toBeInTheDocument()
  await expect.element(button('Next')).not.toBeInTheDocument()
  const pages = backend.calls.filter((c) => c.name === 'developer/resources').map((c) => c.args)
  expect(pages).toContainEqual({ meshes: 40, textures: 0, limit: 40 })
  expect(pages.at(-1)).toEqual({ meshes: 0, textures: 0, limit: 40 })
  expect(backend.calls.find((c) => c.name === 'developer/resources/clear')?.project).toBe(5)
})

test('cancelling while a source path is saving prevents the deferred export', async () => {
  const worker = new Worker()
  let unlock!: () => void
  const path = worker.save(new Promise<void>((resolve) => (unlock = resolve)))
  let started = false
  const exportTask = worker.run(() => {
    started = true
    throw new Error('unexpected export')
  })
  expect(worker.running).toBe(true)
  worker.cancel()
  unlock()
  await Promise.all([path, exportTask])
  expect(started).toBe(false)
  expect(worker.running).toBe(false)
  expect(worker.error).toBeUndefined()
})
