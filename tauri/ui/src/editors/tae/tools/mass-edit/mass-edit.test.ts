import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { FormField, FoundState, PlanState } from '../../../../bindings/ed-tae/tae_edit'
import type { TimeActPanels } from '../../../../bindings/ed-tae/ui'
import Panel from '../../ui/Panel.test.svelte'
import SearchTool from '../SearchTool.svelte'
import { formsOf } from '../state.svelte'
import MassEdit from './MassEdit.svelte'
import { MassEditForm } from './state.svelte'

setTexts({
  TAE_MassEditTool_Applied: 'Changed {0}.',
  TAE_MassEditTool_Applied_Save_All: 'Use {0}.',
  TAE_MassEditTool_Changes_Skipped: '{0} left out:',
  TAE_MassEditTool_Changes_Summary: '{0} changes to {1} events in {2} animations',
  TAE_MassEditTool_Create_Summary: '{0} new in {1}',
  TAE_MassEditTool_Delete_Confirm_Text: 'Delete {0} with {1}?',
  TAE_MassEditTool_Deleted_Animations: 'Deleted {0} animations.',
  TAE_MassEditTool_Duplicate_Summary: '{0} copies',
  TAE_MassEditTool_Event_Match_Text: 'Types like {0}',
  TAE_MassEditTool_Event_Text_Preview: 'Type has {0}',
  TAE_MassEditTool_Field_Event_Count: '(in {0} events)',
  TAE_MassEditTool_Matches_Animations: '{0} animations',
  TAE_MassEditTool_Matches_Events: '{0} events in {1} animations',
  TAE_MassEditTool_Matches_Filtered: '({0} shown)',
  TAE_SearchTool_Results: '{0} results',
})

let view = 300
// What a view has is kept outside of its tools
beforeEach(() => void view++)

const shown: TimeActPanels = {
  scanned: 5,
  toScan: 5,
  hasBehaviors: false,
  hasAssets: true,
  canSaveDeflate: true,
  source: 11,
  sourceName: 'c0000',
  kind: 'Character',
  isWaiting: false,
  timeAct: 21,
  timeActName: 'a000',
  isReadable: true,
  nameMask: 'aXXX',
  warning: null,
  animation: null,
  animationName: null,
  whyNotRegister: null,
  copied: null,
  docs: [7],
  version: 1,
}
const field = (name: string, more: Partial<FormField> = {}): FormField => ({
  name,
  label: name,
  kind: 'Any',
  valueType: null,
  count: 3,
  operators: [],
  choices: [],
  ...more,
})
const choices = [
  { label: 'On (1)', value: '1' },
  { label: 'Off (0)', value: '0' },
]
const times: FormField = { ...field('Times'), kind: 'Times', operators: ['Shift', 'Scale', 'SetLength'] }
const loops = field('Loops', { label: 'Is Looping', valueType: 'u8', kind: 'NumberBool', choices })

async function setup(of: typeof MassEdit | typeof SearchTool, more: MockHandlers = {}) {
  const lists = fakeLists({
    'tae/found': [
      { id: 41, cells: ['a000_003000  Attack'] },
      { id: 42, cells: ['a000_003001  Sound'] },
    ],
    'tae/mass-edit/plan': [{ id: 51, cells: ['a000_003000  Attack: 1 -> 2'] }],
  })
  let state: FoundState | null = null
  const plan: PlanState = { count: 2, lines: 4, animations: 1, unchanged: 0, skipped: 1 }
  const mock = mockBackend({
    ...lists.handlers,
    'tae/view/panels': () => shown,
    'tae/view/state': () => ({
      ...{ view, source: 11, sourceName: 'c0000', isActionSource: false, isWaiting: false, timeAct: 21 },
      ...{ animation: null, events: [], eventFilter: '', version: 1, docs: [] },
    }),
    'settings/get': () => ({}),
    'tae/mass-edit/event-types': () => [
      { eventType: 1, label: '[1] Attack' },
      { eventType: 127, label: '[127] Sound' },
    ],
    'tae/mass-edit/condition-fields': ({ target, eventType }) => {
      if (target === 'Animations') return [field('ID')]
      return [field('StartTime'), ...(eventType === 1 ? [loops] : [])]
    },
    'tae/mass-edit/step-fields': () => [times, { ...loops, count: 1, operators: ['Set', 'Toggle'] }],
    'tae/mass-edit/new-event-fields': () => [{ ...loops, operators: ['Set', 'Toggle'] }],
    'tae/mass-edit/skips': () => [{ reason: 'No template', count: 1, first: [{ found: 42, label: 'a000_003001' }] }],
    'tae/found/state': () => state,
    'tae/found/clear': () => (state = null),
    'tae/found/show': () => ({ view, time: null }),
    'tae/mass-edit/find': ({ scope, filter }) => {
      const isAboutEvents = filter.target === 'Events'
      state = {
        ...{ scope, isAboutEvents, isRunning: false, isTruncated: false, isStale: false, count: 3, animations: 2 },
        ...{ sources: 1, eventsInAnimations: isAboutEvents ? 0 : 9, plan: null, applied: null },
      }
      return null
    },
    'tae/mass-edit/plan': () => {
      state = { ...state!, plan }
      return null
    },
    'tae/mass-edit/apply': () => {
      const applied = { action: 'Edited', count: 2, animations: 1, stale: 0 } as const
      state = { ...state!, plan: null, applied }
      return applied
    },
    'tae/mass-edit/delete': () => {
      const applied = { action: 'DeletedAnimations', count: 3, animations: 0, stale: 0 } as const
      state = { ...state!, plan: null, applied }
      return applied
    },
    ...more,
  })
  const page = await render(Panel, { of, view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name: `TAE_MassEditTool_${name}`, exact: true })
  const choose = async (combo: string, option: string | RegExp) => {
    await page.getByRole('combobox', { name: new RegExp(`^TAE_MassEditTool_${combo}: `) }).click()
    await screen.getByRole('option', { name: option }).click()
  }
  const shows = (combo: string, text: string) =>
    page.getByRole('combobox', { name: `TAE_MassEditTool_${combo}: ${text}`, exact: true })
  const tab = (name: string) => page.getByRole('tab', { name: `TAE_MassEditTool_Tab_${name}` }).click()
  const plans = () => sent('tae/mass-edit/plan').map((args) => (args as { edit: unknown }).edit)
  return { mock, page, sent, button, choose, shows, tab, plans }
}

test('a filter with a chosen type and a condition', async () => {
  const { page, sent, button, choose, shows } = await setup(MassEdit)
  await choose('Event_Header', '[1] Attack')
  await choose('Conditions_Header', /Is Looping \(Loops\)/)
  await choose('Step_Value_Hint', 'On (1)')
  await button('Find').click()
  await expect.element(page.getByText(/^\s*3 events in 2 animations/)).toBeVisible()
  // The filter of the list
  await expect.element(page.getByText(/\(2 shown\)/)).toBeVisible()
  const condition = { field: 'Loops', isPicked: true, comparison: 'Equals', value: '1', value2: '' }
  const filter = { target: 'Events', animation: '', eventType: 1, event: '', exact: false, conditions: [condition] }
  expect(sent('tae/mass-edit/find')).toEqual([{ view, scope: 'CurrentTimeAct', filter }])

  // Another type hasn't the field
  await choose('Event_Header', '[127] Sound')
  await expect.element(page.getByText('TAE_MassEditTool_Matches_Stale')).toBeVisible()
  await expect.element(shows('Conditions_Header', 'TAE_MassEditTool_Field_Any')).toBeVisible()
})

test('a type can be typed instead of chosen', async () => {
  const { page, sent, button, shows } = await setup(MassEdit)
  const type = page.getByRole('combobox', { name: /^TAE_MassEditTool_Event_Header: / })
  await type.click()
  await screen.getByRole('combobox', { name: 'KIT_Search' }).fill('Sou')
  await screen.getByRole('option', { name: 'Types like Sou' }).click()
  await expect.element(shows('Event_Header', 'Type has Sou')).toBeVisible()
  // Enter prefers what is there
  await type.click()
  await screen.getByRole('combobox', { name: 'KIT_Search' }).fill('Atta')
  await userEvent.keyboard('{Enter}')
  await expect.element(shows('Event_Header', '[1] Attack')).toBeVisible()
  await type.click()
  await screen.getByRole('combobox', { name: 'KIT_Search' }).fill('xyz')
  await userEvent.keyboard('{Enter}')
  await button('Find').click()
  await vi.waitFor(() =>
    expect(sent('tae/mass-edit/find')).toMatchObject([{ filter: { event: 'xyz', eventType: null } }]),
  )
})

test('a scope needs a selection', async () => {
  const { page, button, choose } = await setup(MassEdit)
  await choose('Scope_Header', 'TAE_MassEditTool_Scope_Selected_Events')
  await expect.element(page.getByText('TAE_MassEditTool_Scope_No_Events')).toBeVisible()
  await expect.element(button('Find')).toBeDisabled()
  // Animations have no selected events
  await choose('Target_Header', 'TAE_MassEditTool_Target_Animations')
  await expect.element(page.getByText('TAE_MassEditTool_Scope_No_Animation')).toBeVisible()
})

test('steps are planned as they are written, then applied', async () => {
  const { page, sent, button, choose, tab, plans } = await setup(MassEdit)
  await tab('Edit')
  await expect.element(page.getByText('TAE_MassEditTool_Edit_No_Matches')).toBeVisible()
  await tab('Find')
  await button('Find').click()
  await expect.element(page.getByText(/^\s*3 events in 2 animations/)).toBeVisible()
  await tab('Edit')
  await expect.element(page.getByText('TAE_MassEditTool_Changes_No_Steps')).toBeVisible()
  await page.getByRole('combobox', { name: /^TAE_MassEditTool_Step_Pick_Field: / }).click()
  await expect.element(screen.getByRole('option', { name: /Is Looping.*in 1 events/ })).toBeVisible()
  await screen.getByRole('option', { name: 'Times', exact: true }).click()
  await page.getByRole('textbox', { name: 'TAE_MassEditTool_Step_Frames_Hint' }).fill('5')
  await userEvent.keyboard('{Enter}')
  const step = { field: 'Times', operator: 'Shift', value: '5', inFrames: true }
  await vi.waitFor(() => expect(plans().at(-1)).toEqual({ kind: 'edit', steps: [step] }))
  await expect.element(page.getByText('4 changes to 2 events in 1 animations')).toBeVisible()
  expect(plans()).toHaveLength(2)

  // A line and what was left out lead there
  await page.getByRole('button', { name: /1 -> 2/ }).click()
  await page.getByRole('button', { name: 'No template (1)' }).click()
  await page.getByRole('button', { name: 'a000_003001', exact: true }).click()
  await vi.waitFor(() => expect(sent('tae/found/show')).toHaveLength(2))
  expect(sent('tae/found/show')).toEqual([51, 42].map((found) => ({ view, finder: 'MassEdit', found })))

  await button('Apply').click()
  await expect.element(page.getByText('Changed 2.')).toBeVisible()
  await expect.element(page.getByText('TAE_MassEditTool_Applied_Find_Again')).toBeVisible()
  await expect.element(button('Apply')).not.toBeInTheDocument()
  // It is done, so nothing is planned until something else is found
  expect(plans()).toHaveLength(2)
})

test('new events, and copies of animations', async () => {
  const { page, button, choose, shows, tab, plans } = await setup(MassEdit, {
    'tae/mass-edit/plan': ({ edit }) => {
      if (edit.kind === 'create' && edit.start === 'x')
        throw new ApiError({ code: 'Invalid', message: 'Not a time', details: null })
      return null
    },
  })
  await button('Find').click()
  await expect.element(page.getByText(/^\s*3 events in 2 animations/)).toBeVisible()
  await tab('Edit')
  await choose('Action_Header', 'TAE_MassEditTool_Action_Create')
  await expect.element(page.getByText('TAE_MassEditTool_Create_Pick_Event', { exact: true })).toBeVisible()
  await choose('Placement_Header', 'TAE_MassEditTool_Placement_Each_Event')
  await choose('Create_Event_Header', '[127] Sound')
  const create = {
    ...{ kind: 'create', eventType: 127, placement: 'AlongsideEachEvent', start: '0', end: '0' },
    ...{ inFrames: true, skipExisting: true, steps: [] },
  }
  await vi.waitFor(() => expect(plans().at(-1)).toEqual(create))
  await page.getByRole('textbox', { name: 'TAE_MassEditTool_Create_Start_Offset_Hint' }).fill('x')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toHaveTextContent('Not a time')

  await tab('Find')
  await choose('Target_Header', 'TAE_MassEditTool_Target_Animations')
  await button('Find').click()
  await expect.element(page.getByText(/^\s*3 animations/)).toBeVisible()
  await tab('Edit')
  // They have nothing to place an event by
  await expect.element(shows('Placement_Header', 'TAE_MassEditTool_Placement_Each_Animation')).toBeVisible()
  await choose('Create_Kind_Header', 'TAE_MassEditTool_Create_Kind_Copies')
  await page.getByRole('textbox', { name: 'TAE_MassEditTool_Duplicate_Offset_Header' }).fill('100')
  await page.getByRole('checkbox', { name: 'TAE_MassEditTool_Duplicate_Next_Free' }).click()
  await vi.waitFor(() => expect(plans().at(-1)).toEqual({ kind: 'copy', offset: '100', takeNextFree: true }))
})

test('animations are deleted after a question', async () => {
  const { page, sent, button, choose, tab } = await setup(MassEdit)
  await choose('Target_Header', 'TAE_MassEditTool_Target_Animations')
  await choose('Scope_Header', 'TAE_MassEditTool_Scope_All_Sources')
  await button('Find').click()
  await expect.element(page.getByText(/^\s*3 animations/)).toBeVisible()
  await tab('Edit')
  await expect.element(page.getByText('TAE_MassEditTool_Global_Undo_Warning')).toBeVisible()
  await choose('Action_Header', 'TAE_MassEditTool_Action_Delete')
  await button('Delete').click()
  const dialog = screen.getByRole('alertdialog').or(screen.getByRole('dialog'))
  await expect.element(dialog.getByText('Delete 3 with 9?')).toBeVisible()
  await dialog.getByRole('button', { name: 'TAE_MassEditTool_Delete_Cancel' }).click()
  expect(sent('tae/mass-edit/delete')).toEqual([])
  await button('Delete').click()
  await dialog.getByRole('button', { name: 'TAE_MassEditTool_Delete', exact: true }).click()
  await expect.element(page.getByText('Deleted 3 animations.')).toBeVisible()
  await expect.element(page.getByText('Use EDITOR_Menubar_Action_SaveAll.')).toBeVisible()
})

test('what a search was for', () => {
  const form = new MassEditForm()
  const query = { animation: '', event: 'Sou', field: '', comparison: 'Contains', value: '5', value2: '' } as const
  form.load({ scope: 'AllSources', query: { ...query, exact: true } })
  expect(form.inputs).toMatchObject({ scope: 'AllSources', filter: { target: 'Events', event: 'Sou', exact: true } })
  expect(form.inputs.filter.conditions).toEqual([
    { field: '', isPicked: false, comparison: 'Equals', value: '5', value2: '' },
  ])
  form.load({ scope: 'CurrentSource', query: { ...query, event: '', value: '', animation: 'x', exact: false } })
  expect(form.inputs.filter).toMatchObject({ target: 'Animations', animation: 'x', event: '' })
})

test('the results of a search are found again', async () => {
  const state: FoundState = {
    ...{ scope: 'CurrentTimeAct', isRunning: false, isTruncated: false, isStale: false, isAboutEvents: false },
    ...{ count: 2, animations: 2, sources: 1, eventsInAnimations: 0, plan: null, applied: null },
  }
  const { page, sent } = await setup(SearchTool, {
    'tae/search': () => null,
    'tae/found/state': () => (sent('tae/search').length ? state : null),
  })
  await page.getByRole('textbox', { name: 'TAE_SearchTool_Animation' }).fill('attack')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('2 results')).toBeVisible()
  await page.getByRole('button', { name: 'TAE_SearchTool_Send_To_Mass_Edit' }).click()
  await vi.waitFor(() => expect(sent('tae/mass-edit/find')).toHaveLength(1))
  expect(sent('tae/mass-edit/find')).toMatchObject([
    { scope: 'CurrentTimeAct', filter: { target: 'Animations', animation: 'attack' } },
  ])
  expect(formsOf(1, view).massEdit.tab).toBe('find')
})
