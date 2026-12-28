import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { setTexts } from '$lib/kit'
import type { GameFileChecks } from '../../../bindings/ed-text/tools'
import FileChecks from '../FileChecks.svelte'

setTexts({
  GAMELINK_Files_Hint: 'Live game reload is unavailable.',
  GAMELINK_Files_Selected: 'Check selection',
  GAMELINK_Files_Container: 'Check container',
  GAMELINK_Files_Modified: 'Check unsaved files',
  GAMELINK_Files_Size: '{0} bytes',
  GAMELINK_Files_Dirty: 'Unsaved',
  GAMELINK_Files_Range: 'IDs {0} to {1}',
  GAMELINK_Files_Snapshot: '{0} · Files {1} · Errors {2}',
  GAMELINK_Files_NoProfile: 'No profile.',
  GAMELINK_Files_NoFiles: 'No matching files.',
  INTERFACE_Message_Box_Cancel: 'Cancel',
})

const snapshot: GameFileChecks = {
  game: 'ER',
  supported: true,
  files: [
    { name: 'Goods', path: '/msg/item.dcx', modified: true, bytes: 45, range: [-1, 11], error: null },
    { name: 'Weapon', path: '/msg/item.dcx', modified: false, bytes: null, range: null, error: 'Invalid FMG' },
  ],
}
const button = (name: string) => page.getByRole('button', { name })

test('one invalid file leaves the successful checks visible and a failed task clears them', async () => {
  const start = vi.fn((source: string) => ({
    done: source === 'Container' ? Promise.resolve(snapshot) : Promise.reject(new Error('Select a file')),
    cancel: vi.fn(),
  }))
  await render(FileChecks, { start, sources: ['Selected', 'Container'] })
  await expect.element(page.getByText('Live game reload is unavailable.')).toBeVisible()
  await expect.element(button('Check unsaved files')).not.toBeInTheDocument()
  await button('Check container').click()
  await expect.element(page.getByText('ER · Files 2 · Errors 1')).toBeVisible()
  await expect.element(page.getByText('Unsaved')).toBeVisible()
  await expect.element(page.getByText('45 bytes')).toBeVisible()
  await expect.element(page.getByText('IDs -1 to 11')).toBeVisible()
  await expect.element(page.getByText('Invalid FMG')).toBeVisible()
  await button('Check selection').click()
  await expect.element(page.getByText('Select a file')).toBeVisible()
  await expect.element(page.getByText('Goods')).not.toBeInTheDocument()
  expect(start).toHaveBeenLastCalledWith('Selected')
})

test('a late reply from a cancelled check cannot replace the next report', async () => {
  let finish!: (value: GameFileChecks) => void
  const done = new Promise<GameFileChecks>((resolve) => (finish = resolve))
  const cancel = vi.fn(async () => {})
  const start = (source: string) => ({
    done: source === 'Selected' ? done : Promise.resolve({ ...snapshot, files: [], supported: false }),
    cancel,
  })
  await render(FileChecks, { start, sources: ['Selected', 'Modified'] })
  await button('Check selection').click()
  await button('Cancel').click()
  expect(cancel).toHaveBeenCalledOnce()
  await button('Check unsaved files').click()
  await expect.element(page.getByText('No matching files.')).toBeVisible()
  finish(snapshot)
  await done
  await expect.element(page.getByText('No profile.')).toBeVisible()
  await expect.element(page.getByText('Goods')).not.toBeInTheDocument()
})

test('closing a tool cancels its running check', async () => {
  const cancel = vi.fn(async () => {})
  const start = () => ({ done: new Promise<GameFileChecks>(() => {}), cancel })
  const tool = await render(FileChecks, { start, sources: ['Selected'] })
  await button('Check selection').click()
  await tool.unmount()
  expect(cancel).toHaveBeenCalledOnce()
})
