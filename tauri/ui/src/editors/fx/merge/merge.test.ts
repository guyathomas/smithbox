import { expect, test } from 'vitest'
import { page as browser } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Tool from './Tool.test.svelte'

test('assign an incoming effect a new ID and review removals and resource imports', async () => {
  const list = fakeLists({
    'fx/merge': [{ id: 12, cells: ['Conflict', 'Unresolved', '1141', 'Both added', '', '2', '3', ''] }],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const settings: Partial<Settings> = {
    FxEditor_Merge_Source_Type: 2,
    FxEditor_Merge_Conflict_Mode: 2,
    FxEditor_Merge_Bring_Resources: true,
  }
  const counts = { added: 0, changed: 0, conflicts: 1, removed: 0, unresolved: 1 }
  const review = {
    run: 4,
    summary: 'Review f1141',
    notices: [],
    extras: [],
    groups: [{ id: 5, label: 'f1141', included: true, counts }],
    unresolved: 1,
  }
  let active = false
  let removals = 'false'
  const mock = mockBackend({
    ...list.handlers,
    'list/open': plain('list/open'),
    'list/refresh': plain('list/refresh'),
    'project/list': () => ({ projects: [], open: [], selected: null, loading: null }),
    'settings/get': () => settings,
    'settings/set': (args) => {
      Object.assign(settings, (args as { values: Partial<Settings> }).values)
      queueMicrotask(() => mock.emit({ kind: 'settings-changed', keys: Object.keys(settings) } as never))
      return null
    },
    'platform/pick-file': () => '/mods/test.ffxbnd',
    'fx/merge/state': () => (active ? review : null),
    'fx/merge/details': () => ({
      controls: [
        {
          key: 'remove',
          label: 'Remove from binder',
          value: removals,
          options: [
            ['false', 'Keep'],
            ['true', 'Take'],
          ],
        },
      ],
      comparisons: [['Proxy', [null, '43', '23']]],
      notices: [{ text: 'f1141 uses f23', details: 'Missing proxy target' }],
    }),
    'fx/merge/option': ({ value }) => {
      removals = value
      return null
    },
    'fx/merge/analyse': () => {
      active = true
      return null
    },
    'fx/merge/clear': () => {
      active = false
      return null
    },
    'fx/merge/new-id': () => {
      review.unresolved = counts.unresolved = 0
      return null
    },
    'fx/merge/apply': () => {
      active = false
      return { messages: ['Added an effect'] }
    },
  } as MockHandlers)
  const page = await render(Tool, { project: 117 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  await button('FX_Merge_Browse_Binder').click()
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('Review f1141')).toBeVisible()
  await expect.element(page.getByText('f1141 uses f23')).toBeVisible()
  await page.getByRole('combobox', { name: 'Remove from binder: Keep' }).click()
  await browser.getByRole('option', { name: 'Take' }).click()
  await expect
    .poll(() => sent('fx/merge/option'))
    .toEqual([{ view: 1, run: 4, group: 5, key: 'remove', value: 'true' }])
  const field = page.getByRole('textbox', { name: 'MERGE_Renumber' })
  await field.fill('1142')
  await page.getByText('Review f1141').click()
  await expect.poll(() => sent('fx/merge/new-id')).toEqual([{ view: 1, run: 4, item: 12, value: '1142' }])
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(page.getByText('Added an effect')).toBeVisible()
  await page.getByRole('checkbox', { name: 'FX_Merge_Bring_Resources' }).click()
  await expect.poll(() => settings.FxEditor_Merge_Bring_Resources).toBe(false)
})
