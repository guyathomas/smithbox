import { expect, test } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import FrameSpeed from '../measure/FrameSpeed.svelte'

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
  const input = screen.getByRole('spinbutton', { name: /C# median/ })
  if (value) await input.fill(value)
  await screen.getByRole('button', { name: 'Start' }).click()
  await expect.element(screen.getByText('Smithbox-Frame-Speed.txt')).toBeVisible()
  expect(report).toContain('C# median delay   ' + saved)
  expect(report).toContain('No adapter')
  expect(report).toContain('1080p delivery    unverified')
})
