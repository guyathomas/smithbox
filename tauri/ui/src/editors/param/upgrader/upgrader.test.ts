import { afterEach, expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { shell } from '$lib/shell'
import type { AppError } from '../../../bindings/contract'
import type { Upgrade, UpgradeCheck } from '../../../bindings/ed-param/upgrader'
import Panel from './Panel.test.svelte'

setTexts({
  PARAM_Upgrader_Status_Prepared: 'Ready: {0} steps, {1} conflicts',
  PARAM_Upgrader_Steps: 'Steps: {0}',
  PARAM_Upgrader_Replaced_Params: 'Replaced: {0}',
  PARAM_Upgrader_Removed_Params: 'Removed: {0}',
  PARAM_Upgrader_Missing_Step: 'Nothing reaches {0}',
  PARAM_Upgrader_Version_Mismatch_Hint: '{0} < {1}',
  PARAM_Upgrader_Generator_Source_Game: 'Game ({0})',
  PARAM_Upgrader_Generator_Source_Snapshot: 'Copy ({0})',
  PARAM_Upgrader_Generator_Notes: 'Notes ({0})',
})

const old: Upgrade = {
  isSupported: true,
  projectVersion: '1.15.0',
  gameVersion: '1.16.1',
  isNeeded: true,
  check: null,
  missing: null,
  error: null,
  generated: null,
  generatorError: null,
}
const ready: UpgradeCheck = {
  versions: ['1.15.0', '1.16.0', '1.16.1'],
  conflicts: 3,
  replaced: [],
  removed: [],
  state: 'Ready',
}

afterEach(() => {
  shell.tasks = []
})

async function setup(change: Partial<Upgrade> = {}, more: MockHandlers = {}) {
  const state = { ...old, ...change }
  const lists = fakeLists({
    'param/upgrade/conflicts': [
      { id: 1, cells: ['EquipParamWeapon (2)'], heading: true, open: false },
      { id: 2, cells: ['Row 100: yours 5'], depth: 1 },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'param/upgrade': () => state,
    'param/upgrade/snapshots': () => [
      { version: '11500000', text: '1.15.0' },
      { version: '11600000', text: '1.16.0' },
      { version: '11610000', text: '1.16.1' },
    ],
    'param/upgrade/check': () => {
      state.check = ready
      return null
    },
    'param/upgrade/apply': () => {
      Object.assign(state, { projectVersion: '1.16.1', isNeeded: false, check: { ...ready, state: 'Applied' } })
      return null
    },
    ...more,
  })
  const page = await render(Panel)
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, state, button: (name: string) => page.getByRole('button', { name }) }
}

const CHECK = 'PARAM_Upgrader_Action_Check_for_Conflicts'
const APPLY = 'PARAM_Upgrader_Action_Apply_Upgrade'
const GENERATE = 'PARAM_Upgrader_Generator_Generate'

test('a game without upgrades', async () => {
  const { page, button } = await setup({ isSupported: false })
  await expect.element(page.getByText('PARAM_Upgrader_Not_Supported')).toBeVisible()
  await expect.element(button(CHECK)).not.toBeInTheDocument()
})

test('nothing to do', async () => {
  const { page, button } = await setup({ isNeeded: false, projectVersion: '1.16.1' })
  await expect.element(page.getByText('PARAM_Upgrader_No_Upgrade_Needed')).toBeVisible()
  await expect.element(button(CHECK)).not.toBeInTheDocument()
  await expect.element(page.getByText('1.16.1 < 1.16.1')).not.toBeInTheDocument()
})

test('from the check to the upgrade', async () => {
  const { page, sent, button } = await setup()
  await expect.element(page.getByText('1.15.0 < 1.16.1')).toBeVisible()
  await expect.element(button(APPLY)).not.toBeInTheDocument()

  await button(CHECK).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Ready: 2 steps, 3 conflicts')
  await expect.element(page.getByText('Steps: 1.15.0 > 1.16.0 > 1.16.1')).toBeVisible()

  // The view of the panel is where a conflict shows its row
  await page.getByText('EquipParamWeapon (2)').click()
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { view: 2, open: [1] } }))
  await page.getByText('Row 100: yours 5').click()
  await vi.waitFor(() => expect(sent('list/select')).toMatchObject([{ rows: { kind: 'One', id: 2 } }]))

  await button(APPLY).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('PARAM_Upgrader_Status_Applied')
  await expect.element(page.getByText('PARAM_Upgrader_No_Upgrade_Needed')).toBeVisible()
  await expect.element(page.getByText('Row 100: yours 5')).toBeVisible()
  await expect.element(button(APPLY)).not.toBeInTheDocument()
})

test('no conflicts', async () => {
  const { page } = await setup({ check: { ...ready, conflicts: 0 } })
  await expect.element(page.getByText('PARAM_Upgrader_No_Conflicts')).toBeVisible()
  await expect.element(page.getByRole('tree')).not.toBeInTheDocument()
})

test('params that were changed after the check', async () => {
  const { mock, page, state, sent, button } = await setup({ check: ready })
  await expect.element(button(APPLY)).not.toHaveAttribute('aria-disabled')
  state.check = { ...ready, state: 'Outdated' }
  mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version: 9, docs: [5], ids: 'All' })
  await expect.element(page.getByRole('status')).toHaveTextContent('PARAM_Upgrader_Status_Outdated')
  await expect.element(button(APPLY)).toHaveAttribute('aria-disabled', 'true')
  await button(APPLY).click({ force: true })
  expect(sent('param/upgrade/apply')).toEqual([])
})

test('a failure is shown until the next try', async () => {
  let error: AppError | null = { code: 'Io', message: 'No regulation.bin', details: 'It is gone' }
  // As Rust, which keeps all but that it was cancelled
  const check = () => {
    state.error = error?.code === 'Cancelled' ? null : error
    if (error) throw new ApiError(error)
    return null
  }
  const { page, state, button } = await setup({}, { 'param/upgrade/check': check })
  await button(CHECK).click()
  await expect.element(page.getByRole('alert').getByText('No regulation.bin')).toBeVisible()
  error = null
  await button(CHECK).click()
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()

  error = { code: 'Cancelled', message: 'Cancelled', details: null }
  await button(CHECK).click()
  await expect.element(button(CHECK)).not.toHaveAttribute('aria-disabled')
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('what failed while the page was closed', async () => {
  const error: AppError = { code: 'Io', message: 'No regulation.bin', details: null }
  const { page } = await setup({ error, generatorError: { ...error, message: 'No older one' } })
  await expect.element(page.getByRole('alert').getByText('No regulation.bin')).toBeVisible()
  // The part that makes diffs is closed otherwise
  await expect.element(page.getByRole('alert').getByText('No older one')).toBeVisible()
})

test('an upgrade that could not be saved until the user did', async () => {
  const upgraded = { projectVersion: '1.16.1', isNeeded: false }
  const { mock, page, state } = await setup({ ...upgraded, check: { ...ready, state: 'NotSaved' } })
  await expect.element(page.getByRole('status')).toHaveTextContent('PARAM_Upgrader_Save_Failed')
  state.check = { ...ready, state: 'Applied' }
  mock.emit({ kind: 'files-changed', project: 1, unsaved: [] })
  await expect.element(page.getByRole('status')).toHaveTextContent('PARAM_Upgrader_Status_Applied')
})

test('params that the upgrade takes from the project', async () => {
  const { page, state, mock } = await setup({ check: ready })
  await expect.element(page.getByText(/^Steps/)).toBeVisible()
  await expect.element(page.getByText(/^Replaced|^Removed/)).not.toBeInTheDocument()
  state.check = { ...ready, replaced: ['EquipParamGoods', 'NpcParam'], removed: ['Mine'] }
  mock.emit({ kind: 'files-changed', project: 1, unsaved: [] })
  await expect.element(page.getByText('Replaced: EquipParamGoods, NpcParam')).toBeVisible()
  await expect.element(page.getByText('Removed: Mine')).toBeVisible()
})

test('a check that began before the page was opened', async () => {
  const task = { project: 1, command: 'param/upgrade/check', title: 'Checking', message: '', state: 'Running' } as const
  shell.tasks = [{ ...task, id: 40, progress: 0.4 }]
  const cancel = vi.fn(() => null)
  const { mock, page, state, button } = await setup({ check: ready }, { 'task/cancel': cancel })
  await expect.element(page.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '40')
  await expect.element(button(CHECK)).toHaveAttribute('aria-disabled', 'true')
  await expect.element(page.getByText(/^Steps/)).not.toBeInTheDocument()
  await page.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await vi.waitFor(() => expect(cancel).toHaveBeenCalledOnce())

  state.check = { ...ready, conflicts: 7 }
  shell.tasks = []
  mock.emit({ kind: 'task', ...task, id: 40, progress: 1, state: 'Done' })
  await expect.element(page.getByText('Ready: 2 steps, 7 conflicts')).toBeVisible()
})

test('a step that is missing is made from a kept copy', async () => {
  const { page, state, sent, button } = await setup(
    { missing: '1.16.1' },
    {
      'param/upgrade/generate': () => {
        Object.assign(state, {
          missing: null,
          generated: { text: 'Made it', notes: ['A field moved', 'Another moved'] },
        })
        return null
      },
    },
  )
  await expect.element(page.getByText('Nothing reaches 1.16.1')).toBeVisible()
  await expect.element(page.getByText('Copy (1.16.0)')).toBeVisible()
  await button(GENERATE).click()
  await expect.element(page.getByText('Made it')).toBeVisible()
  expect(sent('param/upgrade/generate')).toEqual([
    { older: { kind: 'Snapshot', version: '11600000' }, newer: { kind: 'Game' } },
  ])
  await expect.element(page.getByText('Nothing reaches 1.16.1')).not.toBeInTheDocument()
  await expect.element(page.getByText('A field moved')).not.toBeVisible()
  await page.getByText('Notes (2)').click()
  await expect.element(page.getByText('A field moved')).toBeVisible()
})

test('upgrade data from a file', async () => {
  const pick = vi.fn(() => 'D:\\old\\regulation.bin' as string | null)
  const { page, state, sent, button } = await setup(
    {},
    {
      'param/upgrade/snapshots': () => [],
      'param/upgrade/generate': () => {
        state.generatorError = { code: 'Invalid', message: 'The wrong way round', details: null }
        throw new ApiError(state.generatorError)
      },
      'param/upgrade/folder': () => 'C:\\Diffs',
      'platform/pick-file': pick,
      'platform/open-folder': () => null,
    },
  )
  await page.getByText('PARAM_Upgrader_Generator_Header').click()
  await expect.element(page.getByText('PARAM_Upgrader_Generator_No_File')).toBeVisible()
  await expect.element(button(GENERATE)).toHaveAttribute('aria-disabled', 'true')
  await button('DIALOG_Select').click()
  await expect.element(page.getByText('D:\\old\\regulation.bin')).toBeVisible()

  // Cancelled: what was chosen stays
  pick.mockReturnValue(null)
  await button('DIALOG_Select').click()
  await button(GENERATE).click()
  await expect.element(page.getByRole('alert').getByText('The wrong way round')).toBeVisible()
  expect(sent('param/upgrade/generate')).toEqual([
    { older: { kind: 'File', path: 'D:\\old\\regulation.bin' }, newer: { kind: 'Game' } },
  ])

  await button('PARAM_Upgrader_Generator_Open_Folder').click()
  await vi.waitFor(() => expect(sent('platform/open-folder')).toEqual(['C:\\Diffs']))
})
