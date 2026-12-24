import { afterEach, expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EventFlagsArgs, EventFlagState } from '../../../bindings/sb-process/event_flags'
import { ago, clock } from '../time'
import Tool from './Tool.svelte'

setTexts({
  EVENTFLAG_Tool_Not_Supported: 'Not for this game',
  EVENTFLAG_Tool_Paused: 'Paused',
  EVENTFLAG_Tool_Pause: 'Pause',
  EVENTFLAG_Tool_Resume: 'Resume',
  EVENTFLAG_Tool_Interval: 'Interval',
  EVENTFLAG_Tool_Interval_Value: '{0} s',
  EVENTFLAG_Tool_Flags_Header: 'Flags',
  EVENTFLAG_Tool_View_Changed: 'Changed',
  EVENTFLAG_Tool_View_Log: 'Log',
  EVENTFLAG_Tool_View_On: 'All ON',
  EVENTFLAG_Tool_View_Range: 'Range',
  EVENTFLAG_Tool_Filter_Hint: 'Filter',
  EVENTFLAG_Tool_Range_Needed: 'Type a range',
  EVENTFLAG_Tool_Not_Watching: 'Not read yet',
  EVENTFLAG_Tool_Count: '{0} flag(s)',
  EVENTFLAG_Tool_Count_Truncated: 'First {0} flags',
  EVENTFLAG_Tool_Marker_Load: 'Save loaded',
  EVENTFLAG_Tool_Find_Params: 'Search in Params',
  EVENTFLAG_Tool_Copy_Id: 'Copy ID',
  EVENTFLAG_Tool_On: 'ON',
  EVENTFLAG_Tool_Off: 'OFF',
  EVENTFLAG_Tool_Ago_Seconds: '{0} s ago',
  EVENTFLAG_Tool_Ago_Minutes: '{0} min ago',
  EVENTFLAG_Tool_Written: '{0} (Smithbox)',
  EVENTFLAG_Tool_Write_Id_Hint: 'Flag ID',
  EVENTFLAG_Tool_Write_Current: 'Currently: {0}',
  EVENTFLAG_Write_Not_Stored: "Flag {0} isn't stored",
  EVENTFLAG_Tool_Set_On: 'Set ON',
  EVENTFLAG_Tool_Set_Off: 'Set OFF',
  EVENTFLAG_Tool_Confirm_Title: 'Change Event Flag',
  EVENTFLAG_Tool_Confirm_Text: 'Set flag {0} {1}?',
  EVENTFLAG_Tool_Confirm_Change: 'Change',
  EVENTFLAG_Tool_Confirm_Cancel: 'Cancel',
})

const watching: EventFlagState = {
  supported: true,
  unavailable: null,
  status: 'Watching',
  message: 'Watching the flags',
  options: { paused: false, interval: 50 },
  since: Date.now(),
  stored: 7000,
  skipped: 0,
  unknown: 0,
  lastWrite: null,
  version: 1,
}

const row = (id: number, flag: number, state: string, name = '', more: { written?: boolean } = {}) => ({
  id,
  cells: [String(Date.now() - 5000), String(flag), state, name, 'Map m10', '', '1', more.written ? 'written' : ''],
})

afterEach(() => vi.restoreAllMocks())

/** The tool beside a game that `change` changes. */
async function setup(first: Partial<EventFlagState> = {}, props = {}, more: MockHandlers = {}) {
  let state = { ...watching, ...first }
  const on = new Map([
    [71, true],
    [72, false],
  ])
  // The mock's filter looks in the first cell, which is a time here
  const lists = fakeLists({ 'event-flags/flags': [row(1, 71, 'on', 'Door'), row(2, 72, 'off', '', { written: true })] })
  const change = (next: Partial<EventFlagState>) => (state = { ...state, ...next, version: state.version + 1 })
  const mock = mockBackend({
    ...lists.handlers,
    'event-flags/poll': () => state,
    'event-flags/options': (options) => change({ options }),
    'event-flags/found': ({ view, filter }: EventFlagsArgs) => ({
      count: lists.rows['event-flags/flags']!.length,
      truncated: view === 'On',
      needsRange: view === 'Range' && !filter,
      version: state.version,
      docs: [],
    }),
    'event-flags/flag': ({ flag }) => ({
      on: on.get(flag) ?? null,
      stored: on.has(flag),
      summary: null,
      tooltip: null,
      version: state.version,
      docs: [],
    }),
    'event-flags/write': ({ flag, on: next }) => {
      on.set(flag, next)
      return change({ lastWrite: { message: `Flag ${flag} set`, failed: false } })
    },
    ...more,
  })
  const page = await render(Tool, props)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const calls = (name: string) => mock.calls.filter((call) => call.name === name)
  return { page, lists, change, button, calls }
}

test('the game is asked in turns until the tool is closed, and a new flag is listed', async () => {
  const { page, lists, change, calls } = await setup()
  await expect.element(page.getByText('Watching the flags')).toBeVisible()
  await expect.element(page.getByText('Door')).toBeVisible()
  await expect.element(page.getByText(/ s ago \(Smithbox\)/)).toBeVisible()
  // Nothing has changed, so the list isn't asked for again
  await vi.waitFor(() => expect(calls('event-flags/poll').length).toBeGreaterThan(4))
  const asked = calls('list/refresh').length
  await vi.waitFor(() => expect(calls('event-flags/poll').length).toBeGreaterThan(8))
  expect(calls('list/refresh')).toHaveLength(asked)

  lists.rows['event-flags/flags']!.unshift({ id: 3, cells: [String(Date.now()), 'Load'] })
  change({})
  await expect.element(page.getByText('Save loaded')).toBeVisible()
  await expect.element(page.getByText('3 flag(s)')).toBeVisible()

  await page.unmount()
  const polls = calls('event-flags/poll').length
  await new Promise((resolve) => setTimeout(resolve, 200))
  expect(calls('event-flags/poll').length).toBeLessThanOrEqual(polls + 1)
})

test('a game or a system without flags is asked once', async () => {
  for (const [first, text] of [
    [{ supported: false }, 'Not for this game'],
    [{ unavailable: 'Only on Windows' }, 'Only on Windows'],
  ] as const) {
    const { page, calls } = await setup(first)
    await expect.element(page.getByText(text)).toBeVisible()
    await expect.element(page.getByRole('radiogroup')).not.toBeInTheDocument()
    await new Promise((resolve) => setTimeout(resolve, 150))
    expect(calls('event-flags/poll')).toHaveLength(1)
    await page.unmount()
  }
})

test('what failed is shown', async () => {
  const fails = () => {
    throw new ApiError({ code: 'Refused', message: 'The offsets are damaged', details: null })
  }
  const { page } = await setup({}, {}, { 'event-flags/poll': fails })
  await expect.element(page.getByRole('alert')).toMatchTextContent('The offsets are damaged')
})

test('pausing and the interval', async () => {
  const { page, button, calls } = await setup()
  await button('Pause').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Paused')
  expect(calls('event-flags/options').at(-1)!.args).toEqual({ paused: true, interval: 50 })
  await button('Resume').click()
  await expect.element(button('Pause')).toBeVisible()
  await page.getByRole('combobox', { name: /Interval/ }).click()
  await page.getByRole('option', { name: '0.5 s' }).click()
  await vi.waitFor(() => expect(calls('event-flags/options').at(-1)!.args).toEqual({ paused: false, interval: 500 }))
})

test('the views and their filter', async () => {
  const { page, calls } = await setup()
  await page.getByRole('radio', { name: 'All ON' }).click()
  await expect.element(page.getByText('First 2 flags')).toBeVisible()
  await page.getByRole('radio', { name: 'Range' }).click()
  await expect.element(page.getByText('Type a range')).toBeVisible()
  await page.getByPlaceholder('Filter').fill('70-79')
  await vi.waitFor(() => expect(calls('event-flags/found').at(-1)!.args).toEqual({ view: 'Range', filter: '70-79' }))
  await expect.element(page.getByText('Type a range')).not.toBeInTheDocument()
})

test('before a game is found nothing can be changed', async () => {
  const { page, button } = await setup({ status: 'NotRunning', message: 'Start the game', since: null })
  await expect.element(page.getByRole('status')).toHaveTextContent('Start the game')
  await page.getByRole('radio', { name: 'All ON' }).click()
  await expect.element(page.getByText('Not read yet')).toBeVisible()
  await page.getByPlaceholder('Flag ID').fill('71')
  await expect.element(button('Set OFF')).toHaveAttribute('aria-disabled', 'true')
})

test('a double click searches for the flag', async () => {
  const go = vi.fn()
  const { page, calls } = await setup({}, { searches: [{ label: 'EVENTFLAG_Tool_Find_Params', go }] })
  await page.getByText('Door').dblClick()
  await vi.waitFor(() => expect(go).toHaveBeenCalledWith(71))
  await page.getByText('Door').click({ button: 'right' })
  await expect.element(page.getByRole('menuitem', { name: 'Set ON' })).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('menuitem', { name: 'Search in Params' }).click()
  expect(go).toHaveBeenCalledTimes(2)
  expect(calls('event-flags/write')).toHaveLength(0)
})

test('changing a flag is confirmed once, and one click is one change', async () => {
  const { page, button, calls } = await setup({}, { click: 'toggle' })
  const id = page.getByPlaceholder('Flag ID')
  await id.fill('99')
  await expect.element(page.getByText("Flag 99 isn't stored")).toBeVisible()
  await expect.element(button('Set ON')).toHaveAttribute('aria-disabled', 'true')
  await id.fill('71')
  await expect.element(page.getByText('Currently: ON')).toBeVisible()
  await button('Set OFF').click()
  await expect.element(page.getByText('Set flag 71 OFF?')).toBeVisible()
  await button('Cancel').click()
  await expect.element(page.getByText('Set flag 71 OFF?')).not.toBeInTheDocument()
  expect(calls('event-flags/write')).toHaveLength(0)

  await button('Set OFF').click()
  await button('Change').click()
  await expect.element(page.getByText('Flag 71 set')).toBeVisible()
  await expect.element(page.getByText('Currently: OFF')).toBeVisible()
  expect(calls('event-flags/write').map(({ args }) => args)).toEqual([{ flag: 71, on: false }])

  // The row still says what it was then
  await page.getByText('Door').dblClick()
  await expect.element(page.getByText('Currently: ON')).toBeVisible()
  await new Promise((resolve) => setTimeout(resolve, 100))
  expect(calls('event-flags/write').map(({ args }) => args)).toEqual([
    { flag: 71, on: false },
    { flag: 71, on: true },
  ])
})

test('times', () => {
  const now = new Date(2026, 0, 2, 14, 3, 9, 430).getTime()
  expect(clock(now)).toBe('14:03:09')
  expect(clock(now, true)).toBe('14:03:09.4')
  expect(ago(now, now - 50)).toBe('0 s ago')
  expect(ago(now, now + 59_999)).toBe('59 s ago')
  expect(ago(now, now + 60_000)).toBe('1 min ago')
  expect(ago(now, now + 3_600_000)).toBe('14:03:09')
})
