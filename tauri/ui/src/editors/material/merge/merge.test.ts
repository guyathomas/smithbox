import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { EditorMergeState, MergeFileDetails } from '../../../bindings/ed-material/merge'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Panel from '../Panel.test.svelte'
import Merge from './Merge.svelte'

const group = (id: number, label: string) => ({
  id,
  label,
  included: false,
  counts: { added: 0, changed: 1, removed: 0, conflicts: 0, unresolved: 0 },
})
const review: EditorMergeState = {
  run: 32,
  extras: [],
  unresolved: 0,
  notices: [],
  summary: 'Two materials',
  groups: [group(93, 'Body · MATBIN'), group(94, 'Cape · MATBIN')],
}

test('review a filtered material and add a numbered copy to another binder', async () => {
  let plan: EditorMergeState | null = null
  const settings: Partial<Settings> = {
    MaterialEditor_Merge_Source_Type: 2,
    MaterialEditor_Merge_Conflict_Mode: 2,
    MaterialEditor_Merge_Include_Additions: true,
    MaterialEditor_Merge_Include_Removals: true,
  }
  const list = fakeLists({
    'material/merge': [{ id: 11, cells: ['Changed', 'Theirs', 'Cape', 'shader.spx', 'old', 'mine', 'theirs'] }],
  })
  const controls: MergeFileDetails = {
    comparisons: [['Params → Rain', ['Int 1', 'Int 1', 'Int 24']]],
    notices: [{ text: 'Name in use', details: 'Choose a different name' }],
    controls: [
      {
        key: 'mode',
        label: 'Action',
        value: 'Merge',
        options: [
          ['Merge', 'Merge'],
          ['AddNumbered', 'Add numbered'],
        ],
      },
    ],
  }
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const backend = mockBackend({
    ...list.handlers,
    'list/open': plain('list/open'),
    'list/refresh': plain('list/refresh'),
    'project/list': () => ({ projects: [], open: [], selected: null, loading: null }),
    'settings/get': () => settings,
    'platform/pick-file': () => '/exports/set.json',
    'material/merge/state': () => plan,
    'material/merge/clear': () => {
      plan = null
      return null
    },
    'material/merge/analyse': () => {
      plan = review
      return null
    },
    'material/merge/details': ({ group }) => (group === 94 ? controls : { controls: [], notices: [], comparisons: [] }),
    'material/merge/option': ({ key, value }) => {
      if (key === 'mode')
        controls.controls.push({
          key: 'binder',
          label: 'Binder',
          value: '1',
          options: [
            ['1', 'Base'],
            ['2', 'DLC'],
          ],
        })
      controls.controls.find((control) => control.key === key)!.value = value
      return null
    },
    'material/merge/apply': () => {
      plan = null
      return { messages: ['Added Cape_2'] }
    },
  } as MockHandlers)
  const calls = (name: string) => backend.calls.filter((call) => call.name === name).map((call) => call.args)
  const tool = await render(Panel, { of: Merge, project: 205 })
  const button = (name: string) => tool.getByRole('button', { name, exact: true })
  await button('MAT_Merge_Browse_Json').click()
  await expect.element(tool.getByRole('radio', { name: 'MAT_Merge_Conflict_Mode_Skip' })).toBeChecked()
  await expect.element(tool.getByRole('checkbox', { name: 'MAT_Merge_Include_Removals' })).not.toBeInTheDocument()
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(tool.getByText('Two materials')).toBeVisible()
  await tool.getByRole('searchbox', { name: 'MERGE_Filter_Name' }).fill('cap')
  await expect.element(button('Body · MATBIN')).not.toBeInTheDocument()
  await expect.element(button('Cape · MATBIN')).toBeVisible()
  await expect.element(tool.getByText('Name in use')).toBeVisible()
  await expect.element(tool.getByRole('cell', { name: 'Int 24' })).toBeVisible()
  await tool.getByRole('combobox', { name: 'Action: Merge' }).click()
  await page.getByRole('option', { name: 'Add numbered' }).click()
  await tool.getByRole('combobox', { name: 'Binder: Base' }).click()
  await page.getByRole('option', { name: 'DLC' }).click()
  await expect
    .poll(() => calls('material/merge/option'))
    .toEqual([
      { view: 0, run: 32, group: 94, key: 'mode', value: 'AddNumbered' },
      { view: 0, run: 32, group: 94, key: 'binder', value: '2' },
    ])
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(tool.getByText('Added Cape_2')).toBeVisible()
  expect(calls('material/merge/apply')).toEqual([{ view: 0, run: 32 }])
})
