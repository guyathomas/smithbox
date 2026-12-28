import { expect, test } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Tool from './Tool.test.svelte'

test('keep a character’s split binders together, and include animation clips only on request', async () => {
  const list = fakeLists({
    'tae/merge': [{ id: 12, cells: ['Added', 'Theirs', 'a000 → 50', '', '', '', '2 events', ''] }],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const settings: Partial<Settings> = {
    TimeActEditor_Merge_Source_Type: 1,
    TimeActEditor_Merge_Conflict_Mode: 2,
    TimeActEditor_Merge_Include_Clips: true,
  }
  const counts = { added: 1, changed: 0, conflicts: 0, removed: 0, unresolved: 0 }
  const extras = ['/chr/c1234.anibnd.dcx', '/chr/c1234_a00_hi.anibnd.dcx', '/chr/c2345.anibnd.dcx']
  const review = {
    run: 4,
    summary: 'Review time acts',
    notices: [],
    extras,
    groups: [{ id: 5, label: 'c0000', included: true, counts }],
    unresolved: 0,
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
    'platform/pick-folder': () => '/mods',
    'tae/merge/state': () => (active ? review : null),
    'tae/merge/analyse': () => {
      active = true
      return null
    },
    'tae/merge/clear': () => {
      active = false
      return null
    },
    'tae/merge/apply': () => {
      active = false
      return { messages: ['Added an animation'] }
    },
  } as MockHandlers)
  const page = await render(Tool, { project: 116 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const check = (name: string) => page.getByRole('checkbox', { name, exact: true })
  await button('TAE_Merge_Browse_Folder').click()
  await check('TAE_Merge_Include_Clips').click()
  await expect.poll(() => settings.TimeActEditor_Merge_Include_Clips).toBe(false)
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('Review time acts')).toBeVisible()
  expect(mock.calls.find((c) => c.name === 'tae/merge/analyse')?.args).toMatchObject({
    view: 1,
    clips: false,
    from: { kind: 'Folder', path: '/mods' },
  })
  await check(extras[0]!).click()
  await expect.element(check(extras[1]!)).toBeChecked()
  await expect.element(check(extras[2]!)).not.toBeChecked()
  await check(extras[1]!).click()
  await expect.element(check(extras[0]!)).not.toBeChecked()
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(page.getByText('Added an animation')).toBeVisible()
})
