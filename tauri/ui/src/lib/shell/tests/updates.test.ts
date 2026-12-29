import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { Check } from '../../../bindings/sb-release/updater'
import Updates from '../Updates.svelte'

setTexts({
  SHELL_Release_Title: 'Updates',
  SHELL_Release_Install: 'Choose a folder',
  SHELL_Release_Available: '{0} is available',
  SHELL_Release_Pick: 'Where to install',
  SHELL_Release_Open: 'Open folder',
  SHELL_Release_Installed: 'Installed {0}',
  SHELL_Release_After: 'Start the new copy manually',
  SHELL_Release_NoChecksum: 'Missing checksum for {0}',
  SHELL_Release_Retry: 'Check again',
  SHELL_Release_Current: 'Current version {0}',
  SHELL_Release_Cancelled: 'Cancelled',
  KIT_Close: 'Close',
})

const update: Check = {
  current: '3.0.0',
  latest: 'v3.1',
  file: 'Smithbox-Tauri-linux-x86_64.sbpackage',
  status: 'Available',
  bytes: 1048576,
  offer: { tag: 'v3.1', asset: '5', checksum: 'ab'.repeat(32) },
}
const button = (name: string) => page.getByRole('button', { name, exact: true })

test('checks before installing, waits for consent, then reveals the new copy on demand', async () => {
  const mock = mockBackend({
    'release/check': () => update,
    'release/install': ({ offer, prompt }, cx) => {
      expect(offer).toEqual(update.offer)
      expect(prompt).toBe('Where to install')
      cx.progress(0.6)
      return '/chosen/Smithbox-Tauri-3.1'
    },
    'platform/open-folder': () => null,
  })
  render(Updates)
  await expect.element(button('Choose a folder')).toBeVisible()
  expect(mock.calls.map((c) => c.name)).toEqual(['release/check'])
  await button('Choose a folder').click()
  await expect.element(page.getByText('Installed v3.1')).toBeVisible()
  expect(mock.calls.map((c) => c.name)).toEqual(['release/check', 'release/install'])
  await button('Open folder').click()
  await vi.waitFor(() =>
    expect(mock.calls.at(-1)).toMatchObject({ name: 'platform/open-folder', args: '/chosen/Smithbox-Tauri-3.1' }),
  )
})

test('does not offer installation when GitHub omits the checksum, then allows a fresh check', async () => {
  const mock = mockBackend({ 'release/check': () => ({ ...update, offer: null, status: 'NoChecksum' }) })
  render(Updates)
  await expect.element(page.getByText(/Missing checksum for Smithbox/)).toBeVisible()
  await expect.element(button('Choose a folder')).not.toBeInTheDocument()
  mock.use({ 'release/check': () => ({ ...update, offer: null, status: 'Current' }) })
  await button('Check again').click()
  await expect.element(page.getByText('Current version 3.0.0')).toBeVisible()
  expect(mock.calls.every((c) => c.name === 'release/check')).toBe(true)
})

test('cancelling the native picker leaves the offer available', async () => {
  mockBackend({ 'release/check': () => update, 'release/install': () => null })
  render(Updates)
  await button('Choose a folder').click()
  await expect.element(button('Choose a folder')).toBeEnabled()
  await expect.element(button('Open folder')).not.toBeInTheDocument()
})
