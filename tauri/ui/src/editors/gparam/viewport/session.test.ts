import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import Panel from '../../hkx/Panel.test.svelte'
import Scene from './Scene.test.svelte'
import { finish, invalidation } from './session.svelte'

test('changes only invalidate the affected views and the appropriate map data', () => {
  const check = invalidation(7, () => 1)
  const view = { kind: 'view-changed', editor: 'gparam', project: 7, view: 1, change: 'Selection' } as const
  expect(check(view)).toBe(true)
  expect(check({ ...view, view: 0 })).toBe(false)
  expect(check({ ...view, project: 8 })).toBe(false)
  expect(check({ kind: 'settings-changed', keys: ['Viewport_Enable_Texturing'] })).toBe('reload')
  expect(check({ kind: 'settings-changed', keys: ['GparamEditor_Viewport_Auto_Load_Map'] })).toBe(true)
  expect(check({ kind: 'settings-changed', keys: ['GparamEditor_Highlight_Viewport_Fields'] })).toBe(false)
})

test('the preview can switch to another map while the first one is still loading', async () => {
  setTexts({
    GPARAM_ViewportPreview_Status_Loading: 'Loading {0}',
    GPARAM_ViewportPreview_Load_File_Map: 'Load associated',
    GPARAM_ViewportPreview_Load_Chosen_Map: 'Load picked',
    GPARAM_ViewportPreview_Lit_At: 'Hour {0}',
    GPARAM_ViewportPreview_Follow_Value_Time: 'Follow time',
    GPARAM_ViewportPreview_Unload_Map: 'Unload',
  })
  const backend = mockBackend({
    'gparam/viewport/maps': () => ({
      available: true,
      maps: [
        ['m11_00_00_00', 'Castle'],
        ['m12_00_00_00', 'Shrine'],
      ],
    }),
    'gparam/viewport/choose': () => null,
    'settings/get': () => ({}),
    'settings/set': () => null,
  })
  await render(Panel, { of: Scene, project: 9256, panel: 'gparam/preview' })
  const button = (name: string | RegExp) => page.getByRole('button', { name })
  await expect.element(page.getByText('Hour 6.50')).toBeVisible()
  await expect.element(button('Load picked')).toBeDisabled()
  await button('Load associated').click()
  await expect.element(page.getByText('Loading m11_00_00_00')).toBeVisible()
  const complete = finish(12)
  await button(/m12_00_00_00.*Shrine/).click()
  await button('Load picked').click()
  complete()
  await expect.element(page.getByText('Loading m12_00_00_00')).toBeVisible()
  await button('Unload').click()
  await page.getByRole('checkbox', { name: 'Follow time' }).click()
  await vi.waitFor(() =>
    expect(backend.calls.filter((c) => c.name === 'gparam/viewport/choose').map((c) => c.args)).toEqual([
      { viewport: 12, action: { kind: 'Load', map: 'm11_00_00_00' } },
      { viewport: 12, action: { kind: 'Load', map: 'm12_00_00_00' } },
      { viewport: 12, action: { kind: 'Unload' } },
    ]),
  )
  expect(backend.calls.find((c) => c.name === 'settings/set')?.args).toEqual({
    values: { GparamEditor_Viewport_Follow_Value_Time: true },
  })
})
