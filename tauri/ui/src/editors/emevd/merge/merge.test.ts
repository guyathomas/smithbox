import { expect, test } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Tool from './Tool.test.svelte'

test('renumber an incoming event and change the line policy for a later review', async () => {
  const list = fakeLists({
    'emevd/merge': [{ id: 12, cells: ['Conflict', 'Unresolved', '141', 'Both added', '', '2', '3', ''] }],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const settings: Partial<Settings> = {
    EmevdEditor_Merge_Source_Type: 2,
    EmevdEditor_Merge_Conflict_Mode: 2,
    EmevdEditor_Merge_Lines: true,
  }
  const counts = { added: 0, changed: 0, conflicts: 1, removed: 0, unresolved: 1 }
  const review = {
    run: 4,
    summary: 'Review common',
    notices: [],
    extras: [],
    groups: [{ id: 5, label: 'common_func', included: true, counts }],
    unresolved: 1,
  }
  let active = false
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
    'platform/pick-file': () => '/mods/common_func.emevd',
    'emevd/merge/state': () => (active ? review : null),
    'emevd/merge/analyse': () => {
      active = true
      return null
    },
    'emevd/merge/clear': () => {
      active = false
      return null
    },
    'emevd/merge/new-id': () => {
      review.unresolved = counts.unresolved = 0
      return null
    },
    'emevd/merge/apply': () => {
      active = false
      return { messages: ['Added an event'] }
    },
  } as MockHandlers)
  const page = await render(Tool, { project: 109 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  await button('EMEVD_Merge_Browse_File').click()
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('Review common')).toBeVisible()
  const field = page.getByRole('textbox', { name: 'MERGE_Renumber' })
  await field.fill('142')
  await page.getByText('Review common').click()
  await expect.poll(() => sent('emevd/merge/new-id')).toEqual([{ view: 1, run: 4, item: 12, value: '142' }])
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(page.getByText('Added an event')).toBeVisible()
  review.groups = []
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('MERGE_Plan_Empty', { exact: true })).toBeVisible()
  await page.getByRole('checkbox', { name: 'EMEVD_Merge_Lines' }).click()
  await expect.poll(() => settings.EmevdEditor_Merge_Lines).toBe(false)
})
