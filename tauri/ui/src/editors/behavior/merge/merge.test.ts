import { expect, test } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { BehaviorViewInfo } from '../../../bindings/ed-havok/behavior_ui'
import type { BehaviorMergeReview } from '../../../bindings/ed-havok/merge'
import Panel from '../../hkx/Panel.test.svelte'
import Merge from './Merge.svelte'

test('choose a matching graph, compare against the game and apply a resolved conflict', async () => {
  await screen.viewport(1100, 880)
  const list = fakeLists({
    'behavior/merge/rows': [
      {
        id: 1,
        cells: [
          'Conflict',
          'Root_SM',
          'syncVariableIndex',
          'Left',
          'Right',
          'Turn',
          'Default',
          'Default',
          'Default',
          'Conflict',
        ],
      },
    ],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  let review: BehaviorMergeReview | null = null
  const mock = mockBackend({
    ...list.handlers,
    'list/open': plain('list/open'),
    'list/refresh': plain('list/refresh'),
    'behavior/view/info': () => ({ doc: 6, contents: 'Outline', uncompared: null }) as unknown as BehaviorViewInfo,
    'havok/view/info': () => null as never,
    'settings/get': () => ({ BehaviorEditor_Merge_Last_Folder: '/mods' }),
    'settings/set': () => null,
    'platform/pick-file': () => '/mods/other.behbnd.dcx',
    'behavior/merge/state': () => ({ file: 'c9997.hkx', unsaved: false, original: true, review }),
    'behavior/merge/files': () => ['Behaviors/c1000.hkx', 'Behaviors/c9997.hkx'],
    'behavior/merge/analyse': (input) => {
      review = {
        id: { view: 0, run: 18, revision: 0 },
        input,
        stale: false,
        strategy: 'Default',
        actions: 1,
        chosen: 0,
        conflicts: 1,
        unresolved: 1,
        groups: [{ group: 'Conflict', count: 1, chosen: 0 }],
        notes: [],
      }
      return review
    },
    'behavior/merge/choose': ({ choice }) => {
      review = { ...review!, strategy: choice, chosen: 1, unresolved: 0, id: { view: 0, run: 18, revision: 1 } }
      return review
    },
    'behavior/merge/apply': () => {
      review = null
      return { applied: 1, notes: ['Renumbered new state'], problems: [] }
    },
  })
  await render(Panel, { of: Merge, project: 40196, panel: 'behavior/tools' })
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  await screen.getByRole('button', { name: 'HAVOK_Merge_Pick' }).click()
  await expect.element(screen.getByText('Behaviors/c9997.hkx')).toBeVisible()
  expect(sent('platform/pick-file')[0]).toMatchObject({ folder: '/mods' })
  expect(sent('platform/pick-file')[0]).not.toHaveProperty('place')
  await screen.getByRole('button', { name: 'HAVOK_Merge_Analyze' }).click()
  await expect.element(screen.getByText('· syncVariableIndex')).toBeVisible()
  expect(sent('behavior/merge/analyse')).toEqual([
    { view: 0, source: { path: '/mods/other.behbnd.dcx', entry: 'Behaviors/c9997.hkx' }, base: null },
  ])
  await screen.getByRole('combobox', { name: /^Conflict strategy/ }).click()
  await screen.getByText('HAVOK_Merge_Strategy_PreferTheirs').click()
  await expect.element(screen.getByText('1 of 1 changes selected', { exact: false })).toBeVisible()
  await screen.getByRole('button', { name: 'HAVOK_Merge_Apply' }).click()
  await expect.element(screen.getByText('Renumbered new state')).toBeVisible()
  expect(sent('behavior/merge/apply')).toEqual([{ view: 0, run: 18, revision: 1 }])
})
