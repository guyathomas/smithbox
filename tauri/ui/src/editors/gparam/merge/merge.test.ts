import { expect, test } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import { setTexts } from '$lib/kit'
import type { EditorMergeState } from '../../../bindings/ed-gparam/merge'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Tool from './Tool.test.svelte'

setTexts({ MERGE_Copy: 'Copy {0} files' })
const extra = '/param/drawparam/new.gparam'
const master: EditorMergeState = {
  run: 15,
  summary: 'One modified GPARAM',
  notices: [],
  extras: [extra],
  groups: [
    {
      id: 9,
      label: 'drawparam',
      included: true,
      counts: { added: 0, changed: 0, conflicts: 1, removed: 0, unresolved: 1 },
    },
  ],
  unresolved: 1,
}
let project = 100
async function setup(source: number) {
  const list = fakeLists({
    'gparam/merge': [{ id: 51, cells: ['Conflict', 'Unresolved', 'Sea → depth → 3', 'Value', '1', '2', '3'] }],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const settings: Partial<Settings> = {
    GparamEditor_Merge_Source_Type: source,
    GparamEditor_Merge_Conflict_Mode: 2,
    GparamEditor_Merge_Last_Folder: '/previous',
  }
  let plan: EditorMergeState | null = null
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
    'platform/pick-file': () => '/mod/sea.json',
    'platform/pick-folder': () => '/mod',
    'gparam/merge/state': () => plan,
    'gparam/merge/analyse': () => {
      plan = master
      return null
    },
    'gparam/merge/clear': () => {
      plan = null
      return null
    },
    'gparam/merge/choose': () => {
      plan = { ...master, unresolved: 0 }
      return null
    },
    'gparam/merge/apply': () => {
      plan = null
      return { messages: ['Applied to GPARAM'] }
    },
    'gparam/merge/add-files': () => {
      plan = { ...master, extras: [] }
      return { messages: ['File copied'] }
    },
  } as MockHandlers)
  const page = await render(Tool, { project: project++ })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  return { page, sent, button, settings }
}

test('a transfer merges into the correct view after a conflict choice', async () => {
  const { page, sent, button, settings } = await setup(3)
  await button('GPARAM_Merge_Browse_Transfer').click()
  expect(sent('platform/pick-file')[0]).toMatchObject({ folder: '/previous' })
  expect(sent('platform/pick-file')[0]).not.toHaveProperty('place')
  await expect.poll(() => settings.GparamEditor_Merge_Last_Folder).toBe('/mod')
  await page.getByRole('checkbox', { name: 'MERGE_Include_Removals' }).click()
  await expect.poll(() => settings.GparamEditor_Merge_Include_Removals).toBe(true)
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('One modified GPARAM')).toBeVisible()
  expect(sent('gparam/merge/analyse')).toEqual([
    {
      view: 1,
      conflicts: 'AskEach',
      removals: true,
      clips: true,
      additions: true,
      from: { kind: 'File', path: '/mod/sea.json' },
    },
  ])
  await expect.element(button('TEXT_TextMerge_Action_Apply')).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('radio', { name: 'TEXT_TextMerge_Choice_Theirs' }).click()
  await expect.poll(() => sent('gparam/merge/choose')).toEqual([{ view: 1, run: 15, items: [51], choice: 'Theirs' }])
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(page.getByText('Applied to GPARAM')).toBeVisible()
  expect(sent('gparam/merge/apply')).toEqual([{ view: 1, run: 15 }])
})

test('adding a new stored file is a separate confirmed operation', async () => {
  const { page, sent, button, settings } = await setup(1)
  await button('GPARAM_Merge_Browse_Folder').click()
  expect(sent('platform/pick-folder')[0]).toMatchObject({ folder: '/previous' })
  await expect.poll(() => settings.GparamEditor_Merge_Last_Folder).toBe('/mod')
  await button('TEXT_TextMerge_Action_Analyse').click()
  await page.getByRole('checkbox', { name: extra }).click()
  await button('Copy 1 files').click()
  expect(sent('gparam/merge/add-files')).toEqual([])
  await page.getByRole('dialog').getByRole('button', { name: 'Copy 1 files' }).click()
  await expect.element(page.getByText('File copied')).toBeVisible()
  expect(sent('gparam/merge/add-files')).toEqual([{ view: 1, run: 15, paths: [extra] }])
  expect(sent('gparam/merge/apply')).toEqual([])
})

test('changing the default conflict mode discards the old review', async () => {
  const { page, sent, button, settings } = await setup(3)
  await button('GPARAM_Merge_Browse_Transfer').click()
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('One modified GPARAM')).toBeVisible()
  await page.getByRole('radio', { name: 'TEXT_TextMerge_Conflict_Keep_Mine' }).click()
  await expect.poll(() => settings.GparamEditor_Merge_Conflict_Mode).toBe(0)
  await expect.element(page.getByText('One modified GPARAM')).not.toBeInTheDocument()
  expect(sent('gparam/merge/clear').at(-1)).toEqual({ view: 1 })
})
