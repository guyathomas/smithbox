import { flushSync, type Component } from 'svelte'
import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps, type FakeRow } from '$lib/props/testing'
import type { TimeActGraph, TimeActPanels, TimeActProperties } from '../../../bindings/ed-tae/ui'
import Filters from '../tools/Filters.svelte'
import Graph from './Graph.svelte'
import Panel from './Panel.test.svelte'
import Properties from './Properties.svelte'
import './panels'

setTexts({
  TAE_GraphWindow_Frame: 'Frame: {0}',
  TAE_GraphWindow_Go_To_Source: 'Go to {0}',
  TAE_GraphWindow_Imported_Read_Only: 'From {0}',
  TAE_GraphWindow_Paste_Events: 'Paste {0} events',
  TAE_GraphWindow_Show_All_Types_Hidden: '{0} hidden',
  TAE_GraphWindow_Track_Select_All: 'Select {0}',
  TAE_PropertiesWindow_Animation_Header: 'Animation {0}',
  TAE_PropertiesWindow_Force_Template_Header: 'Use {0} anyway',
  TAE_PropertiesWindow_Force_Template_Summary: '{0} bytes, {1} fixed, {2} dropped',
  TAE_PropertiesWindow_Force_Template_More: 'and {0} more',
  TAE_PropertiesWindow_Multiple_Events_Different_Type: '{0} of other types',
  TAE_PropertiesWindow_No_Template: 'No layout for {0}',
  TAE_PropertiesWindow_TimeAct_Header: 'Time act {0}',
})

const view = 0

const graph: TimeActGraph = {
  animation: 31,
  rows: [
    { id: '1/0', label: '[1] Attack', depth: 0, empty: 'box' },
    { id: '96/0', label: '[96] Effect', depth: 0, empty: 'box' },
  ],
  tracks: [
    { eventType: 1, name: '[1] Attack', count: 1, collapsed: false },
    { eventType: 96, name: '[96] Effect', count: 1, collapsed: true },
  ],
  bars: [],
  extent: [-10, 70],
  length: 60,
  import: null,
  only: null,
  hiddenTypes: 0,
  selected: [],
  revertible: 0,
  copied: 0,
  eventFilter: '',
  docs: [7],
  version: 1,
}
const properties: TimeActProperties = {
  timeAct: 21,
  timeActName: 'a000',
  animation: 31,
  animationName: 'a000_003000',
  events: [],
  selected: 0,
  sameType: true,
  noLayout: null,
  filter: '',
  exact: false,
  docs: [7],
  version: 1,
}
const panels = { source: 11, isWaiting: false, docs: [7], version: 1 } as unknown as TimeActPanels

async function setup(of: Component<Record<string, never>>, handlers: MockHandlers) {
  await screen.viewport(1100, 700)
  const mock = mockBackend({ 'tae/view/panels': () => panels, 'settings/get': () => ({}), ...handlers })
  const page = await render(Panel, { of, view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'view-changed', project: 1, editor: 'tae', view, change: 'Selection' })
  return { mock, page, sent, changed }
}
const nothing = () => null
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

let shown: TimeActGraph
let selected: TimeActProperties
beforeEach(() => {
  shown = graph
  selected = properties
})

async function setupGraph(handlers: MockHandlers = {}) {
  const all = await setup(Graph, {
    'tae/graph': () => shown,
    'tae/graph/event-types': () => [
      { eventType: 1, name: '[1] Attack' },
      { eventType: 96, name: '[96] Effect' },
    ],
    'tae/graph/tracks': nothing,
    'tae/graph/pick': nothing,
    'tae/graph/create': nothing,
    'tae/graph/paste': nothing,
    'tae/view/select-animation': nothing,
    ...handlers,
  })
  const timeline = all.page.getByRole('application')
  await expect.element(timeline).toBeVisible()
  return { ...all, timeline }
}

test('the playhead starts again with another animation', async () => {
  const { page, timeline, changed } = await setupGraph()
  await timeline.click({ position: { x: 600, y: 200 } })
  await userEvent.keyboard('{End}')
  await expect.element(page.getByText('Frame: 60')).toBeVisible()
  await userEvent.keyboard(',')
  await expect.element(page.getByText('Frame: 59')).toBeVisible()
  await userEvent.keyboard(' ')
  await expect.element(page.getByRole('button', { name: 'TAE_GraphWindow_Pause' })).toBeVisible()
  shown = { ...graph, animation: 32 }
  changed()
  await expect.element(page.getByText('Frame: 0')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'TAE_GraphWindow_Play' })).toBeVisible()
})

test('without the loop it stops at the end', async () => {
  shown = { ...graph, length: 6 }
  const { page } = await setupGraph()
  await page.getByRole('checkbox', { name: 'TAE_GraphWindow_Loop' }).click()
  await page.getByRole('button', { name: 'TAE_GraphWindow_Play' }).click()
  await expect.element(page.getByText('Frame: 6')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'TAE_GraphWindow_Play' })).toBeVisible()
  // Inspect the restart before the first animation callback. A slow
  // browser round trip can outlast this entire 200 ms clip.
  const play = page.getByRole('button', { name: 'TAE_GraphWindow_Play' }).element() as HTMLButtonElement
  flushSync(() => play.click())
  expect(page.getByText('Frame: 0').element()).toBeVisible()
  expect(page.getByRole('button', { name: 'TAE_GraphWindow_Pause' }).element()).toBeVisible()
})

test('the menu of a track', async () => {
  const { page, timeline, sent, changed } = await setupGraph()
  const open = (row: number) => timeline.click({ button: 'right', position: { x: 60, y: 34 + row * 21 } })
  await open(0)
  await item('Select 1').click()
  await open(1)
  await expect.element(item('TAE_GraphWindow_Track_Show_All')).not.toBeInTheDocument()
  await item('TAE_GraphWindow_Track_Expand').click()
  await vi.waitFor(() =>
    expect(sent('tae/graph/tracks')).toEqual([
      { view, change: { kind: 'Select', eventType: 1 } },
      { view, change: { kind: 'Collapse', eventType: 96, collapsed: false } },
    ]),
  )
  shown = { ...graph, hiddenTypes: 2 }
  changed()
  await page.getByRole('button', { name: '2 hidden' }).click()
  await vi.waitFor(() => expect(sent('tae/graph/tracks').at(-1)).toEqual({ view, change: { kind: 'ShowAll' } }))
})

test('an event is added where the right click was', async () => {
  shown = { ...graph, copied: 2 }
  const { page, timeline, sent } = await setupGraph()
  const open = () => timeline.click({ button: 'right', position: { x: 600, y: 200 } })
  await open()
  await vi.waitFor(() => expect(sent('tae/graph/pick')).toEqual([{ view, pick: { kind: 'none' } }]))
  await userEvent.keyboard('eff')
  await expect.element(page.getByRole('option')).toHaveTextContent('[96] Effect')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('tae/graph/create')).toHaveLength(1))
  const { frame, eventType } = sent('tae/graph/create')[0] as { frame: number; eventType: number }
  expect([eventType, Number.isInteger(frame), frame > 0]).toEqual([96, true, true])
  await expect.element(page.getByRole('option')).not.toBeInTheDocument()
  await open()
  await page.getByRole('button', { name: 'Paste 2 events' }).click()
  await vi.waitFor(() => expect(sent('tae/graph/paste')).toEqual([{ view, frame }]))
})

test('the events of another animation are only shown', async () => {
  const origin = { name: 'a000_003005', origin: 35, originName: 'a000_003005', originTimeAct: 'a000' }
  shown = { ...graph, import: origin }
  const { page, timeline, sent } = await setupGraph()
  await expect.element(page.getByText('From a000_003005')).toBeVisible()
  const add = page.getByRole('button', { name: 'TAE_GraphWindow_Add_Event' })
  await expect.element(add).toHaveAttribute('aria-disabled', 'true')
  await timeline.click({ button: 'right', position: { x: 600, y: 200 } })
  await item('Go to a000_003005').click()
  await vi.waitFor(() => expect(sent('tae/view/select-animation')).toEqual([{ view, animation: 35 }]))
  expect(sent('tae/graph/pick')).toEqual([])
})

const time: FakeRow = { path: 'StartTime', widget: { kind: 'Text', multiline: false }, value: ['1 (30f)'] }

async function setupProperties(fields: FakeRow[] = [time], handlers: MockHandlers = {}) {
  const fake = fakeProps({ 21: fields, 31: fields, 41: fields, 42: fields })
  return setup(Properties, { ...fake.handlers, 'tae/properties': () => selected, ...handlers })
}

test('the tab is that of what was selected last', async () => {
  const { page, changed } = await setupProperties()
  const tab = (name: string) => page.getByRole('tab', { name: `TAE_PropertiesWindow_Tab_${name}` })
  const isOpen = (name: string) => expect.element(tab(name)).toHaveAttribute('aria-selected', 'true')
  await isOpen('Animation')
  await expect.element(page.getByText('Animation a000_003000')).toBeVisible()
  selected = { ...properties, events: [41], selected: 2, sameType: false }
  changed()
  await isOpen('Event')
  await expect.element(page.getByText('2 of other types')).toBeVisible()
  // An edit of the time act doesn't leave its tab
  await tab('TimeAct').click()
  selected = { ...selected, timeActName: 'a001' }
  changed()
  await expect.element(page.getByText('Time act a001')).toBeVisible()
  await isOpen('TimeAct')
  selected = { ...properties, animation: 32 }
  changed()
  await isOpen('Animation')
  selected = { ...properties, timeAct: 22, animation: 33 }
  changed()
  await isOpen('TimeAct')
})

test('a layout is put on an event after it was said what that changes', async () => {
  const change = { offset: '+08', field: 'Unk08', old: '01', new: '00' }
  const forced = { name: 'Attack', error: null, count: 3, fixed: 1, dropped: 2, changes: [change] }
  const noLayout = { eventType: 1, reason: 'It is too long', isEmpty: false, forced }
  selected = { ...properties, events: [41], selected: 1, noLayout }
  const { page, sent } = await setupProperties([time], { 'tae/event/force-layout': nothing })
  await expect.element(page.getByText('No layout for 1')).toBeVisible()
  await expect.element(page.getByText('It is too long')).toBeVisible()
  await page.getByText('Use Attack anyway').click()
  await expect.element(page.getByText('3 bytes, 1 fixed, 2 dropped')).toBeVisible()
  await expect.element(page.getByText('and 2 more')).toBeVisible()
  await expect.element(page.getByText('Unk08')).toBeVisible()
  await page.getByRole('button', { name: 'TAE_PropertiesWindow_Force_Template_Apply' }).click()
  await vi.waitFor(() => expect(sent('tae/event/force-layout')).toEqual([{ view, event: 41 }]))
})

test('the events that are edited together are reverted together', async () => {
  selected = { ...properties, events: [41, 42], selected: 2 }
  const data = { status: 'Modified', canRevert: true }
  const vanilla: FakeRow = {
    path: 'Vanilla',
    widget: { kind: 'Custom', name: 'tae/vanilla', data },
    value: ['Changed'],
  }
  const { page, sent } = await setupProperties([vanilla], { 'tae/event/revert': nothing })
  await expect.element(page.getByText('Changed')).toBeVisible()
  await page.getByRole('button', { name: 'TAE_PropertiesWindow_Vanilla_Revert' }).click()
  await vi.waitFor(() => expect(sent('tae/event/revert')).toEqual([{ view, events: [41, 42] }]))
})

test('identical events are only looked for once that is opened', async () => {
  selected = { ...properties, events: [41], selected: 1 }
  const link = { label: 'a001_003000  0 - 1', timeActName: 'a001', animation: 51, event: 61 }
  const { page, sent } = await setupProperties([time], {
    'tae/properties/identical-events': ({ sameTimes }: { sameTimes: boolean }) =>
      sameTimes ? { text: 'None', links: [] } : { text: 'One', links: [link] },
    'tae/view/select-animation': nothing,
    'tae/view/select-events': nothing,
  })
  const title = page.getByRole('button', { name: 'TAE_PropertiesWindow_Identical_Events' })
  await expect.element(title).toBeVisible()
  expect(sent('tae/properties/identical-events')).toEqual([])
  await title.click()
  await page.getByRole('button', { name: /a001_003000/ }).click()
  await vi.waitFor(() => expect(sent('tae/view/select-events')).toEqual([{ view, events: [61], mode: 'Replace' }]))
  expect(sent('tae/view/select-animation')).toEqual([{ view, animation: 51 }])
  await page.getByRole('checkbox', { name: 'TAE_PropertiesWindow_Identical_Events_Same_Times' }).click()
  await expect.element(page.getByText('None')).toBeVisible()
})

test('what the graph shows is chosen in the filters', async () => {
  const { page, sent } = await setup(Filters, { 'settings/set': nothing })
  await page.getByRole('checkbox', { name: 'TAE_Editor_Options_Event_Names' }).click()
  await vi.waitFor(() =>
    expect(JSON.stringify(sent('settings/set'))).toContain('"TimeActEditor_Graph_Display_Event_Names":false'),
  )
})
