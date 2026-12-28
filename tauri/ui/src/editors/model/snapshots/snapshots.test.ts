import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import Panel from '../../map/Panel.test.svelte'
import Snapshots from './Snapshots.svelte'
import type { SnapshotPlan, SnapshotReport } from '../../../bindings/ed-model/snapshots'

setTexts({
  MODEL_RenderSnapshot_Set_Summary: '{0} models captured at {1} by {2}',
  MODEL_RenderSnapshot_Capture: 'Capture set',
  MODEL_RenderSnapshot_Folder_Header: 'Output folder',
  MODEL_RenderSnapshot_Block_No_Folder: 'Choose a folder',
  MODEL_RenderSnapshot_Reload_Set: 'Reload',
  MODEL_RenderSnapshot_Cancel: 'Cancel capture',
  MODEL_RenderSnapshot_Status_Cancelled: 'Cancelled by user',
  MODEL_RenderSnapshot_Status_Done: 'Captured {0} of {1} in {2}',
  MODEL_RenderSnapshot_Failed_Entry: '{0} failed with {1}',
})
const plan: SnapshotPlan = {
  game: 'ER',
  source: '/sets/ER.json',
  size: [320, 240],
  yaw: 27,
  pitch: 12,
  fov: 50,
  time: 0,
  renderMode: 1,
  oracle: false,
  entries: ['c1100', 'c2222'].map((container) => ({
    container,
    model: null,
    shows: null,
    yaw: 27,
    pitch: 12,
    material: null,
    meshes: null,
    output: container + '.png',
  })),
}
const report: SnapshotReport = {
  folder: '/images/ER/Current',
  results: [
    { Container: 'c1100', Model: 'c1100', Image: 'c1100.png', Dirty: false, Outcome: 'ok' },
    { Container: 'c2222', Model: null, Image: 'c2222.png', Dirty: false, Outcome: 'missing' },
  ],
}
let index = 7090
const button = (name: string) => page.getByRole('button', { name, exact: true })
function setup(extra: MockHandlers = {}) {
  const backend = mockBackend({
    'settings/get': () => ({ Developer_Enable_Tools: true, ModelEditor_RenderSnapshot_Folder: '/images' }),
    'settings/set': () => null,
    'model/snapshots/plan': () => plan,
    'model/snapshots/run': () => report,
    ...extra,
  })
  render(Panel, { of: Snapshots, project: ++index })
  return backend
}

test('a run shows failed entries and the location of the completed images', async () => {
  setup()
  await expect.element(page.getByText('2 models captured at 320 by 240')).toBeVisible()
  await button('Capture set').click()
  await expect.element(page.getByText('Captured 1 of 2 in /images/ER/Current')).toBeVisible()
  await expect.element(page.getByText('c2222 failed with missing')).toBeVisible()
})
test('a missing output folder blocks writes while the set remains reloadable', async () => {
  const backend = setup({ 'settings/get': () => ({ ModelEditor_RenderSnapshot_Folder: ' ' }) })
  await expect.element(page.getByText('Choose a folder')).toBeVisible()
  await expect.element(button('Capture set')).toHaveAttribute('aria-disabled', 'true')
  expect(backend.calls.some((c) => c.name === 'model/snapshots/run')).toBe(false)
  backend.use({ 'model/snapshots/plan': () => ({ ...plan, size: [640, 360] }) })
  await button('Reload').click()
  await expect.element(page.getByText('2 models captured at 640 by 360')).toBeVisible()
})
test('the active capture can be stopped without losing access to the tool', async () => {
  const backend = setup({ 'model/snapshots/run': () => new Promise<SnapshotReport>(() => {}) })
  await expect.element(page.getByText('2 models captured at 320 by 240')).toBeVisible()
  await button('Capture set').click()
  await button('Cancel capture').click()
  await expect.element(page.getByText('Cancelled by user')).toBeVisible()
  backend.use({ 'model/snapshots/run': () => report })
  await button('Capture set').click()
  await expect.element(page.getByText('Captured 1 of 2 in /images/ER/Current')).toBeVisible()
})
