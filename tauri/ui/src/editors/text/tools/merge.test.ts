import { expect, test } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { MergeState } from '../../../bindings/ed-text/tools'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { formsOf } from './state.svelte'
import Tool from './Tool.test.svelte'

setTexts({
  TEXT_TextMerge_Fill_Hint: '{0} entries, {1} copies',
  TEXT_TextMerge_Unresolved_Hint: '{0} open',
  TEXT_TextMerge_Row_Versions_TT: '{0}|{1}|{2}',
})

const counts = { added: 1, changed: 0, conflicts: 1, unresolved: 1, removed: 0 }
const plan: MergeState = {
  run: 7,
  summary: 'From mod',
  notices: [{ text: '1 without a match', details: 'New.fmg' }],
  groups: [
    { id: 20, label: 'Weapons', included: true, counts },
    { id: 21, label: 'Goods', included: true, counts: { ...counts, added: 0 } },
  ],
  unresolved: 2,
}

let project = 500
async function setup(settings: Partial<Settings> = {}, more: MockHandlers = {}) {
  project++
  const lists = fakeLists({
    'text/merge': [
      { id: 51, cells: ['Added', 'Theirs', '8', 'Bow', '-', '-', 'Bow'] },
      { id: 52, cells: ['Conflict', 'Unresolved', '2', 'Claymore', 'Sword', 'Blade', 'Claymore'] },
    ],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    lists.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const state: { plan: MergeState | null } = { plan: null }
  const stored: Partial<Settings> = { ...settings }
  const listed = (guid: string, game: number) => ({
    configuration: { guid, name: `Project ${guid}`, projectPath: `/mods/${guid}` },
    game,
  })
  const mock = mockBackend({
    // The filter of this list isn't a text
    ...lists.handlers,
    'list/open': plain('list/open'),
    'list/refresh': plain('list/refresh'),
    'text/view': () => ({ container: null, file: null, selected: 0, active: null, deleted: null, docs: [] }),
    'project/list': () => ({
      projects: [listed('own', 5), listed('a', 5), listed('b', 6)],
      open: [{ id: project, guid: 'own' }],
      selected: project,
      loading: null,
    }),
    'settings/get': () => stored,
    'settings/set': (args) => {
      Object.assign(stored, (args as { values: Partial<Settings> }).values)
      queueMicrotask(() => mock.emit({ kind: 'settings-changed', keys: Object.keys(stored) } as never))
      return null
    },
    'text/merge/languages': () => [
      { category: 2, key: 'English', name: 'English', chosen: true, primary: true },
      { category: 3, key: 'French', name: 'Français', chosen: false, primary: false },
    ],
    'text/merge/state': () => state.plan,
    'text/merge/analyse': () => {
      state.plan = plan
      return null
    },
    'text/merge/clear': () => {
      state.plan = null
      return null
    },
    'text/merge/choose': () => {
      state.plan = { ...plan, unresolved: 0 }
      return null
    },
    'text/merge/include': () => null,
    'text/merge/apply': () => {
      state.plan = null
      return { added: 1, messages: ['Merged'] }
    },
    'text/merge/gaps': () => ({ entries: 1, gaps: 3 }),
    'text/merge/fill': () => 'Added 3',
    ...more,
  } as MockHandlers)
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { sent, state, stored, page: await render(Tool, { which: 'merge', project }) }
}

test('another project is analysed, gone through and applied', async () => {
  const { page, sent } = await setup({ TextEditor_Merge_Conflict_Mode: 2 })
  const analyse = page.getByRole('button', { name: 'TEXT_TextMerge_Action_Analyse' })
  await expect.element(analyse).toHaveAttribute('aria-disabled', 'true')
  // Only those of the same game, and not this one
  await expect.element(page.getByRole('radio', { name: 'Project a' })).toBeInTheDocument()
  expect(page.getByRole('radio', { name: /^Project (own|b)$/ }).elements()).toHaveLength(0)
  await page.getByRole('radio', { name: 'Project a' }).click()
  await analyse.click()
  expect(sent('text/merge/analyse')).toEqual([
    { view: 0, from: { kind: 'Project', guid: 'a' }, languages: [2], conflicts: 'AskEach' },
  ])
  await expect.element(page.getByText('From mod')).toBeInTheDocument()
  const apply = page.getByRole('button', { name: 'TEXT_TextMerge_Action_Apply' })
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')

  await page.getByRole('checkbox', { name: '8' }).click()
  await page.getByRole('radio', { name: 'TEXT_TextMerge_Choice_Theirs' }).click()
  await page.getByRole('checkbox', { name: 'Goods' }).click()
  await expect.poll(() => sent('text/merge/include')).toEqual([{ view: 0, run: 7, group: 21, included: false }])
  expect(sent('text/merge/choose')).toEqual([
    { view: 0, run: 7, items: [51], choice: 'Mine' },
    { view: 0, run: 7, items: [52], choice: 'Theirs' },
  ])
  await page.getByRole('button', { name: 'TEXT_TextMerge_Action_Take_All_Theirs' }).click()
  await expect.poll(() => sent('text/merge/choose').at(-1)).toMatchObject({ items: null, choice: 'Theirs' })

  await apply.click()
  await expect.element(page.getByText('Merged')).toBeInTheDocument()
  await expect.element(page.getByText('1 entries, 3 copies')).toBeInTheDocument()
  await page.getByRole('button', { name: 'TEXT_TextMerge_Action_Fill', exact: true }).click()
  await expect.element(page.getByText('Added 3')).toBeInTheDocument()
  expect(page.getByText('1 entries, 3 copies').elements()).toHaveLength(0)
})

test('a filter shows the files that have such changes', async () => {
  const { page } = await setup()
  await page.getByRole('radio', { name: 'Project a' }).click()
  await page.getByRole('button', { name: 'TEXT_TextMerge_Action_Analyse' }).click()
  await expect.element(page.getByRole('button', { name: 'Goods' })).toBeInTheDocument()
  await page.getByRole('combobox', { name: /^TEXT_TextMerge_Filter_TT/ }).click()
  await page.getByRole('option', { name: 'TEXT_TextMerge_Kind_Add' }).click()
  await expect.element(page.getByRole('button', { name: 'Goods' })).not.toBeInTheDocument()
  await expect.element(page.getByRole('button', { name: 'Weapons' })).toHaveAttribute('aria-pressed', 'true')
})

test('another choice makes the plan one of the past', async () => {
  const { page, sent, stored } = await setup()
  const cleared = () => sent('text/merge/clear').length
  await page.getByRole('radio', { name: 'Project a' }).click()
  await page.getByRole('button', { name: 'TEXT_TextMerge_Action_Analyse' }).click()
  await expect.element(page.getByText('From mod')).toBeInTheDocument()
  const before = cleared()
  await page.getByRole('checkbox', { name: 'Français' }).click()
  await expect.poll(() => stored.TextEditor_Merge_Languages).toBe('English,French')
  expect(cleared()).toBe(before + 1)
  await expect.element(page.getByText('From mod')).not.toBeInTheDocument()
  await page.getByRole('radio', { name: 'TEXT_TextMerge_Source_Json' }).click()
  await expect.poll(() => stored.TextEditor_Merge_Source_Type).toBe(2)
  // An export says itself which language it is
  await expect.element(page.getByText('TEXT_TextMerge_Languages_Json')).toBeInTheDocument()
})

test('a file is picked, and a failure is shown', async () => {
  const { page, sent } = await setup(
    { TextEditor_Merge_Source_Type: 2 },
    {
      'platform/pick-file': () => '/mods/export.json',
      'text/merge/analyse': () => {
        throw new ApiError({ code: 'Refused', message: 'No export', details: null })
      },
    },
  )
  await page.getByRole('button', { name: 'TEXT_TextMerge_Browse_Json' }).click()
  await expect.element(page.getByText('/mods/export.json')).toBeInTheDocument()
  await page.getByRole('button', { name: 'TEXT_TextMerge_Action_Analyse' }).click()
  await expect.element(page.getByText('No export')).toBeInTheDocument()
  expect(sent('text/merge/analyse')[0]).toMatchObject({ from: { kind: 'File', path: '/mods/export.json' } })
  expect(formsOf(project, 0).merge.file).toBe('/mods/export.json')
})

test('choices are made with the keys', async () => {
  const { page, stored } = await setup()
  await page.getByRole('radio', { name: 'TEXT_TextMerge_Conflict_Keep_Mine' }).click()
  await userEvent.keyboard('{ArrowRight}')
  await expect.poll(() => stored.TextEditor_Merge_Conflict_Mode).toBe(1)
})
