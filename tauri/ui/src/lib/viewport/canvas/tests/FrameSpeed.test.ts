import { afterEach, expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import FrameSpeed from '../measure/FrameSpeed.svelte'

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

test.each([
  ['', 'not supplied'],
  ['18.25', '18.25 ms'],
])('the optional C# timing %s is saved even if opening a device fails', async (value, saved) => {
  let report = ''
  mockBackend({
    'frame-speed/open': () => {
      throw new Error('No adapter')
    },
    'frame-speed/save': (text) => {
      report = text
      return 'Smithbox-Frame-Speed.txt'
    },
  })
  const screen = await render(FrameSpeed)
  await expect.element(screen.getByText(/This browser run is for diagnostics/)).toBeVisible()
  const input = screen.getByRole('spinbutton', { name: /C# median/ })
  if (value) await input.fill(value)
  await screen.getByRole('button', { name: 'Start' }).click()
  await expect.element(screen.getByText('Smithbox-Frame-Speed.txt')).toBeVisible()
  expect(report).toContain('C# median delay   ' + saved)
  expect(report).toContain('No adapter')
  expect(report).toContain('1080p delivery    unverified')
  expect(report).toContain('Window    external browser')
})

test.each(['at start', 'during run', 'never'])('the desktop report records loss of focus %s', async (when) => {
  vi.stubGlobal('__TAURI_INTERNALS__', {})
  vi.spyOn(document, 'hasFocus').mockReturnValue(when !== 'at start')
  let report = ''
  mockBackend({
    'frame-speed/open': () => {
      if (when === 'during run') {
        window.dispatchEvent(new FocusEvent('blur'))
        window.dispatchEvent(new FocusEvent('focus'))
      }
      throw new Error('No adapter')
    },
    'frame-speed/save': (text) => {
      report = text
      return 'Smithbox-Frame-Speed.txt'
    },
  })
  const screen = await render(FrameSpeed)
  await screen.getByRole('button', { name: 'Start' }).click()
  await expect.element(screen.getByText('Smithbox-Frame-Speed.txt')).toBeVisible()
  expect(report).toContain('Window    desktop webview')
  expect(report.includes('out of focus')).toBe(when !== 'never')
})
