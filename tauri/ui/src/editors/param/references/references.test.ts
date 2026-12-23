import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ParamGraph } from '../../../bindings/ed-param/references'
import { axisTexts, linePath, ticks } from './chart'
import Color from './Color.svelte'
import Distribution from './Distribution.svelte'
import Graph from './Graph.svelte'
import Page from './Page.test.svelte'
import UsedBy from './UsedBy.svelte'

setTexts({ PARAM_StatisticsMenu_Times: ' times' })

const curve = (change: Partial<ParamGraph> = {}): ParamGraph => ({
  row: 1,
  x: 'Level',
  y: 'Scaling',
  start: 1,
  values: Array.from({ length: 99 }, (_, at) => at * 2),
  min: 0,
  max: 220,
  problem: null,
  version: 1,
  docs: [7],
  ...change,
})

test('the numbers beside a graph are round', () => {
  expect(ticks(1, 99, 5)).toEqual([20, 40, 60, 80])
  expect(ticks(0, 1.05, 5)).toEqual([0, 0.5, 1])
  expect(ticks(-0.35, 0.35, 7)).toEqual([-0.3, -0.2, -0.1, 0, 0.1, 0.2, 0.3])
  // Steps of an axis of whole numbers
  expect(ticks(0, 3, 30, 1)).toEqual([0, 1, 2, 3])
  expect(ticks(5, 5, 4)).toEqual([5])
  // So close together that they are written the same
  const close = ticks(1e12, 1e12 + 1, 5)
  expect(new Set(close).size).toBe(close.length)
  expect(axisTexts([0, 5000])).toEqual(['0', '5000'])
  expect(axisTexts([0, 5000, 2_500_000])).toEqual(['0', '5K', '2.5M'])
})

test('a line of many points keeps every peak', () => {
  expect(linePath([0, 5, 10], 100, (value) => value)).toBe('M0.0,0.0L50.0,5.0L100.0,10.0')
  const values = Array.from({ length: 100_000 }, (_, at) => (at === 54_321 ? 9 : at === 99_999 ? 3 : 1))
  const path = linePath(values, 100, (value) => value)
  expect(path.split('L').length).toBeLessThan(220)
  expect(path).toContain(',9.0')
  expect(path.endsWith('L100.0,3.0')).toBe(true)
})

const setup = (handlers: MockHandlers) => {
  const mock = mockBackend(handlers)
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, sent }
}

test('the graph of a row can be read off and exported', async () => {
  let shown: ParamGraph | null = curve()
  const { mock, sent } = setup({
    'param/references/graph': () => shown,
    'param/references/export-graph': () => null,
  })
  const page = await render(Page, { shown: Graph, given: { view: 0 } })
  const plot = page.getByRole('slider', { name: 'Scaling' })
  await userEvent.tab()
  await userEvent.tab()
  await userEvent.keyboard('{End}{ArrowLeft}')
  await expect.element(plot).toHaveAttribute('aria-valuetext', 'Level 98: 194')
  await expect.element(page.getByText('194')).toBeVisible()
  await userEvent.hover(plot)
  await expect.element(plot).toHaveAttribute('aria-valuetext', 'Level 50: 98')
  await page.getByRole('button').click()
  await vi.waitFor(() => expect(sent('param/references/export-graph')).toEqual([{ view: 0 }]))

  shown = curve({ problem: 'no such field', values: [] })
  mock.emit({ kind: 'doc-changed', project: 1, docs: [7], version: 2, origin: null } as never)
  await expect.element(page.getByText(/no such field/)).toBeVisible()
  expect(page.getByRole('button').query()).toBeNull()
  shown = null
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 0, change: 'Selection' } as never)
  await vi.waitFor(() => expect(page.getByRole('region').query()).toBeNull())
})

test('a colour is written as numbers from 0 to 1', async () => {
  const { sent } = setup({ 'param/references/set-color': () => null })
  const data = { label: 'Light', row: 11, field: 'colR', color: [1, 0, 0] }
  const page = await render(Page, { shown: Color, given: { data } })
  await page.getByRole('button', { name: 'Light: #FF0000' }).click()
  await page.getByRole('textbox').fill('#00FF00')
  await userEvent.keyboard('{Enter}')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('param/references/set-color')).toEqual([{ row: 11, field: 'colR', color: [0, 1, 0] }]),
  )
})

test('how often each value is there, by value or by count', async () => {
  const values = [
    { value: '-1', count: 2 },
    { value: '5', count: 1 },
    { value: '30', count: 7 },
  ]
  setup({ 'param/references/distribution': ({ field }) => ({ field, values, version: 1, docs: [7] }) })
  const onclose = vi.fn()
  const page = await render(Page, { shown: Distribution, given: { view: 0, field: 'weight', onclose } })
  const cells = () =>
    page
      .getByRole('cell')
      .elements()
      .map((cell) => cell.textContent.trim())
  await vi.waitFor(() => expect(cells()).toEqual(['-1', '2 times', '5', '1 times', '30', '7 times']))
  await page.getByRole('button', { name: 'PARAM_StatisticsMenu_Action_Sort_Count' }).click()
  await vi.waitFor(() => expect(cells()).toEqual(['30', '7 times', '-1', '2 times', '5', '1 times']))
  await userEvent.keyboard('{Escape}')
  expect(onclose).toHaveBeenCalledOnce()
})

test('what refers to a row, with links', async () => {
  const use = (text: string, command: string | null) => ({ editor: 'param', text, command })
  const { sent } = setup({
    'param/references/uses': () => [
      use('Shop / equipId / 1 Dagger', 'param/select/-1/Shop/1'),
      use('A map', null),
      use('Shop / equipId / 2 Dagger', 'param/select/-1/Shop/2'),
    ],
    'project/navigate': () => null,
  })
  const onclose = vi.fn()
  const page = await render(Page, { shown: UsedBy, given: { param: 'EquipParamWeapon', id: 1000, onclose } })
  await expect.element(page.getByRole('button', { name: 'A map' })).toBeDisabled()
  expect(sent('param/references/uses')).toEqual([{ param: 'EquipParamWeapon', id: 1000 }])
  // The arrow keys go past what has no link
  const [first, last] = [1, 2].map((row) => page.getByRole('button', { name: `Shop / equipId / ${row} Dagger` }))
  ;(first!.element() as HTMLElement).focus()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(last!).toHaveFocus()
  await userEvent.keyboard('{ArrowUp}{ArrowUp}')
  await expect.element(first!).toHaveFocus()
  await page.getByRole('button', { name: 'Shop / equipId / 2 Dagger' }).click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['param/select/-1/Shop/2']))
  expect(onclose).toHaveBeenCalledOnce()
})

test('a search for uses stops when its window is closed', async () => {
  const { mock } = setup({ 'param/references/uses': () => new Promise(() => {}) })
  const ended = vi.fn()
  mock.use({ 'task/cancel': ended as never })
  const page = await render(Page, { shown: UsedBy, given: { param: 'NpcParam', id: 1, onclose: () => {} } })
  await expect.element(page.getByRole('progressbar')).toBeVisible()
  await page.unmount()
  await vi.waitFor(() => expect(ended).toHaveBeenCalledOnce())
})
