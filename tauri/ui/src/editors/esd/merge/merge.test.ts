import { expect, test } from 'vitest'
import { page as browser } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { fakeLists } from '$lib/kit/testing'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Tool from './Tool.test.svelte'

test('renumber an entry machine, repair menu slots and change the state policy for a later review', async () => {
  const list = fakeLists({
    'esd/merge': [{ id: 12, cells: ['Conflict', 'Unresolved', '1141', 'Both added', '', '2', '3', ''] }],
  })
  const plain = (name: 'list/open' | 'list/refresh') => (args: unknown) =>
    list.handlers[name]!({ ...(args as object), args: null } as never, null as never)
  const settings: Partial<Settings> = {
    EsdEditor_Merge_Source_Type: 2,
    EsdEditor_Merge_Conflict_Mode: 2,
    EsdEditor_Merge_Lists: true,
  }
  const counts = { added: 0, changed: 0, conflicts: 1, removed: 0, unresolved: 1 }
  const review = {
    run: 4,
    summary: 'Review t300000',
    notices: [],
    extras: [],
    groups: [{ id: 5, label: 't300000', included: true, counts }],
    unresolved: 1,
  }
  let active = false
  let slots = 'false'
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
    'platform/pick-file': () => '/mods/t300000.esd',
    'esd/merge/state': () => (active ? review : null),
    'esd/merge/details': () => ({
      controls: [
        {
          key: '24',
          label: 'Fix slots',
          value: slots,
          options: [
            ['false', 'Keep'],
            ['true', 'Renumber'],
          ],
        },
      ],
      comparisons: [],
      notices: [{ text: 'Duplicate slot 1', details: 'Both added a menu item' }],
    }),
    'esd/merge/option': ({ value }) => {
      slots = value
      return null
    },
    'esd/merge/analyse': () => {
      active = true
      return null
    },
    'esd/merge/clear': () => {
      active = false
      return null
    },
    'esd/merge/new-id': () => {
      review.unresolved = counts.unresolved = 0
      return null
    },
    'esd/merge/apply': () => {
      active = false
      return { messages: ['Added a machine'] }
    },
  } as MockHandlers)
  const page = await render(Tool, { project: 113 })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  await button('ESD_Merge_Browse_File').click()
  await button('TEXT_TextMerge_Action_Analyse').click()
  await expect.element(page.getByText('Review t300000')).toBeVisible()
  await expect.element(page.getByText('Duplicate slot 1')).toBeVisible()
  await page.getByRole('combobox', { name: 'Fix slots: Keep' }).click()
  await browser.getByRole('option', { name: 'Renumber' }).click()
  await expect.poll(() => sent('esd/merge/option')).toEqual([{ view: 1, run: 4, group: 5, key: '24', value: 'true' }])
  const field = page.getByRole('textbox', { name: 'MERGE_Renumber' })
  await field.fill('1142')
  await page.getByText('Review t300000').click()
  await expect.poll(() => sent('esd/merge/new-id')).toEqual([{ view: 1, run: 4, item: 12, value: '1142' }])
  await button('TEXT_TextMerge_Action_Apply').click()
  await expect.element(page.getByText('Added a machine')).toBeVisible()
  await page.getByRole('checkbox', { name: 'ESD_Merge_Lists' }).click()
  await expect.poll(() => settings.EsdEditor_Merge_Lists).toBe(false)
})
