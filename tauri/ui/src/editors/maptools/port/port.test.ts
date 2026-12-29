import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import Panel from '../../map/Panel.test.svelte'
import Port from './Port.svelte'

setTexts({
  PORT_Offset: 'Offset',
  PORT_Run: 'Port map',
  PORT_DS3_Map: 'Source map',
  PORT_Target_Map: 'Destination',
  PORT_Objects: 'Port objects',
  PORT_Breakables: 'Breakable objects',
  PORT_Clear_Target: 'Clear target',
  PORT_Finished: '{0} failed, {1} warnings',
  PORT_Report_At: 'Report at {0}',
  MAP_Port_Params_Not_Ready: 'Missing {0}',
  MAP_Port_Map_Loaded_Suffix: '{0} (loaded)',
  MAP_Port_Target_Loaded: 'Unload {0} before porting',
  MAP_Port_Unload_Prompt_Title: 'Unload map?',
  MAP_Port_Unload_Prompt: 'Unload {0} first?',
})
const source = 'm11_00_00_00'
const target = 'm10_00_00_00'
let project = 7200
const action = page.getByRole('button', { name: 'Port map', exact: true })
async function setup(more: MockHandlers = {}, loaded = false) {
  const mock = mockBackend({
    'map/port/projects': () => ({
      pairs: [
        {
          source: 5,
          target: 7,
          id: 'DS3_ER',
          suffix: '',
          sourceMapKey: 'PORT_DS3_Map',
          objects: true,
          breakables: true,
          lightShell: true,
        },
      ],
      projects: [{ guid: 'a', name: 'Previous project', path: 'project', data: 'game', pair: 'DS3_ER' }],
      name: 'Destination project',
      path: '/output',
    }),
    'map/port/maps': () => ({ source: [source], target: [target] }),
    'map/port/params-ready': () => true,
    'map/port/log': () => ({ lines: [], reportPath: null }),
    'map/maps': () => [
      {
        name: target,
        alias: '',
        state: loaded ? 'Open' : 'Closed',
        view: loaded ? 0 : null,
        open: loaded ? { doc: 1, root: 2, unsaved: [], saveError: null } : null,
      },
    ],
    'map/port/run': () => ({
      files: 4,
      rows: 1,
      reportPath: '/report.txt',
      warnings: ['Unmapped surface'],
      notes: ['Run complete'],
    }),
    ...more,
  })
  render(Panel, { of: Port, project: ++project })
  await page.getByRole('button', { name: /Previous project/ }).click()
  await page.getByRole('combobox', { name: /Source map/ }).click()
  await page.getByRole('option', { name: source }).click()
  await page.getByRole('combobox', { name: /Destination/ }).click()
  await page.getByRole('option', { name: new RegExp(target) }).click()
  return (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
}

test('runs against the selected project with finite offsets and shows the final report', async () => {
  const sent = await setup()
  const x = page.getByRole('textbox', { name: 'Offset X' })
  await x.fill('NaN')
  await userEvent.keyboard('{Enter}')
  await expect.element(action).toHaveAttribute('aria-disabled', 'true')
  await x.fill('-2.25')
  await userEvent.keyboard('{Enter}')
  await page.getByRole('checkbox', { name: 'Clear target' }).click()
  await action.click()
  await expect.element(page.getByText('Run complete')).toBeVisible()
  expect(sent('map/port/run')).toEqual([
    {
      source: 'a',
      sourceMap: source,
      targetMap: target,
      offset: [-2.25, 0, 0],
      clearTarget: true,
      collision: true,
      objects: true,
      breakables: true,
      lightShell: false,
    },
  ])
  await expect.element(page.getByText('Unmapped surface')).toBeVisible()
})

test('an unavailable asset param blocks only object conversion', async () => {
  const sent = await setup({ 'map/port/params-ready': () => false })
  await expect.element(page.getByText('Missing AssetEnvironmentGeometryParam')).toBeVisible()
  await expect.element(action).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('checkbox', { name: 'Port objects' }).click()
  await expect
    .element(page.getByRole('checkbox', { name: 'Breakable objects' }))
    .toHaveAttribute('aria-disabled', 'true')
  await action.click()
  await vi.waitFor(() => expect(sent('map/port/run')).toMatchObject([{ objects: false }]))
})

test('shows live output and keeps the report and final warnings after a failed conversion', async () => {
  let stop = () => {}
  let failed = false
  const sent = await setup({
    'map/port/run': async (_, { progress }) => {
      progress(0.4, 'Reading pieces')
      await new Promise<void>((resolve) => (stop = resolve))
      failed = true
      throw new Error('Changed target')
    },
    'map/port/log': () => ({
      lines: [{ text: failed ? 'Skipped an edited model' : 'Found three pieces', warning: failed }],
      reportPath: failed ? '/project/failure.txt' : null,
    }),
  })
  await action.click()
  await expect.element(page.getByRole('log')).toHaveTextContent('Found three pieces')
  stop()
  await expect.element(page.getByRole('log')).toHaveTextContent('Skipped an edited model')
  await expect.element(page.getByText('Report at /project/failure.txt')).toBeVisible()
  const calls = sent('map/port/log')
  expect(calls).toHaveLength(2)
  expect(calls[0]).toEqual(calls[1])
})

test('an open target requires confirmation before requesting unload', async () => {
  const sent = await setup({}, true)
  await action.click()
  await expect.element(page.getByText('Unload map?')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByText('Unload map?')).not.toBeInTheDocument()
  expect(sent('map/unload')).toEqual([])
  expect(sent('map/port/run')).toEqual([])
})
