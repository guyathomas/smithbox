import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import Panel from '../../hkx/Panel.test.svelte'
import Viewer from './Viewer.test.svelte'
import { invalidation } from './session.svelte'

test('one viewer follows all graph views of only its own project', () => {
  const stale = invalidation(3)
  const event = { kind: 'view-changed', editor: 'behavior', project: 3, view: 0, change: 'Selection' } as const
  expect(stale(event)).toBe(true)
  expect(stale({ ...event, view: 5, change: 'Active' })).toBe(true)
  expect(stale({ ...event, project: 4 })).toBe(false)
  expect(stale({ ...event, editor: 'hkx' })).toBe(false)
  expect(stale({ kind: 'settings-changed', keys: ['BehaviorEditor_Viewport_Root_Motion'] })).toBe(true)
  expect(stale({ kind: 'settings-changed', keys: ['Viewport_Enable_Texturing'] })).toBe('reload')
})

test('the viewer shares the selector and catalog, including authority over root motion', async () => {
  setTexts({ BHV_Viewer_Character: 'Model {0}', PREVIEW_Animation_Root: 'Apply travel', BHV_Viewer_Unload: 'Unload' })
  await page.viewport(1100, 830)
  const backend = mockBackend({
    'behavior/viewport/characters': () => [
      { name: 'c2010', alias: 'Knight' },
      { name: 'c2050', alias: 'Merchant' },
    ],
    'behavior/viewport/choose': () => null,
    'settings/get': () => ({}),
    'settings/set': () => null,
    'preview/animation/list': () => ({ source: 'c2000', animations: [{ name: 'a000_003000', id: 3000 }] }),
    'preview/animation/status': () => ({
      supported: true,
      target: 3,
      model: 'c2010',
      active: [
        {
          target: 3,
          model: 'c2010',
          index: 0,
          animation: 'a000_003000',
          playing: false,
          looping: true,
          speed: 1,
          rootMotion: false,
          time: 0,
          duration: 0.5,
          frame: 0,
        },
      ],
    }),
  })
  await render(Panel, { of: Viewer, project: 9104, panel: 'behavior/animation' })
  await expect.element(page.getByText('Model c2010 <Knight>')).toBeInTheDocument()
  await page.getByRole('button', { name: /c2050.*Merchant/ }).click()
  await page.getByRole('button', { name: /a000_004000.*Heavy attack/ }).click()
  await page.getByRole('checkbox', { name: 'Apply travel' }).click()
  await vi.waitFor(() =>
    expect(backend.calls.filter((c) => c.name === 'behavior/viewport/choose').map((c) => c.args)).toEqual([
      { viewport: 9, choice: { kind: 'Character', name: 'c2050' } },
      { viewport: 9, choice: { kind: 'Play', animation: 'a000_004000.hkx' } },
    ]),
  )
  expect(backend.calls.find((c) => c.name === 'settings/set')?.args).toEqual({
    values: { BehaviorEditor_Viewport_Root_Motion: true },
  })
  expect(backend.calls.filter((c) => c.name === 'preview/animation/control')).toHaveLength(0)
})
