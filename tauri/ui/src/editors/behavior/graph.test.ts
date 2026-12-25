import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { BehaviorGraph, BehaviorGraphState, BehaviorGraphView } from '../../bindings/ed-havok/behavior_ui'
import Panel from '../hkx/Panel.test.svelte'
import Graph from './ui/Graph.svelte'

setTexts({ HAVOK_Script_Find_Count: '{0} / {1}', HAVOK_GraphView_Link_TT: '{0} transitions:' })

const crumb = (object: number, name: string) => ({ object, name, label: name })
const state = (object: number, name: string, x: number, more: Partial<BehaviorGraphState> = {}) => ({
  object,
  name,
  label: `${name} [id ${object}]`,
  generator: 'CMSG: Any',
  machine: null,
  isStart: false,
  wildcards: [],
  x,
  y: 0,
  ...more,
})
const graph: BehaviorGraph = {
  states: [
    state(20, 'Idle', 0, { isStart: true }),
    state(21, 'Move', 1, { wildcards: [{ object: 50, event: 'W_Move' }], generator: 'SM: Moving', machine: 12 }),
    state(22, 'Turn', 2),
  ],
  links: [
    { from: 0, to: 1, transitions: [{ object: 40, event: 'Start' }] },
    { from: 1, to: 2, transitions: [{ object: 41, event: 'W_Turn' }] },
  ],
}

let project = 5700
async function setup(view: Partial<BehaviorGraphView> | null = {}, zoom = 1200) {
  await screen.viewport(zoom, 750)
  const shown: BehaviorGraphView = {
    doc: 6,
    machine: crumb(11, 'Locomotion_SM'),
    path: [crumb(10, 'Root_SM')],
    canGoBack: true,
    follows: true,
    state: null,
    transitions: [],
  }
  const now = { view: view && { ...shown, ...view } }
  const id = ++project
  const mock = mockBackend({
    'behavior/graph/view': () => now.view,
    'behavior/graph': () => graph,
    'behavior/graph/select': ({ state, transitions }) => {
      now.view = { ...now.view!, state, transitions }
      mock.emit({ kind: 'view-changed', project: id, editor: 'behavior', view: 0, change: 'Selection' })
      return null
    },
    'behavior/graph/open': () => null,
    'behavior/graph/back': () => null,
    'behavior/graph/follow': () => null,
    'behavior/navigate': () => null,
    'behavior/view/info': () => null,
    'havok/view/info': () => nothing,
    'settings/get': () => ({}),
  })
  await render(Panel, { of: Graph, project: id, panel: 'behavior/graph' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { sent }
}
const nothing = null as never
const node = (name: string) => screen.getByRole('option', { name: new RegExp(`^${name}`) })
const lines = () => document.querySelectorAll('[data-hit="link"]').length

test('without a behavior there is no graph', async () => {
  await setup(null)
  await expect.element(screen.getByText('HAVOK_GraphView_No_Behavior')).toBeVisible()
})

test('states are selected with the mouse and the arrow keys', async () => {
  const { sent } = await setup()
  await node('Idle').click()
  await expect.element(node('Idle')).toHaveAttribute('aria-selected', 'true')
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(node('Move')).toHaveAttribute('aria-selected', 'true')
  // What a state plays is opened, if it is a state machine
  await userEvent.keyboard('{Enter}')
  expect(sent('behavior/graph/open')).toEqual([{ view: 0, machine: 12 }])
  await userEvent.keyboard('{ArrowRight}')
  await expect.element(node('Turn')).toHaveAttribute('aria-selected', 'true')
  await userEvent.keyboard('{Enter}')
  expect(sent('behavior/graph/open')).toHaveLength(1)

  await screen.getByRole('button', { name: 'Root_SM' }).click()
  expect(sent('behavior/graph/open').at(-1)).toEqual({ view: 0, machine: 10 })
  await screen.getByRole('button', { name: 'HAVOK_Cog_Back' }).click()
  expect(sent('behavior/graph/back')).toEqual([{ view: 0 }])
})

test('wildcards are links of the selected state and of the event that is looked for', async () => {
  const { sent } = await setup()
  await expect.element(node('Idle')).toBeVisible()
  await expect.poll(lines).toBe(2)
  await node('Move').click()
  await expect.poll(lines).toBe(3)
  await node('Turn').click()
  await expect.poll(lines).toBe(2)
  await screen.getByRole('textbox', { name: 'HAVOK_GraphView_Highlight_Hint' }).fill('w_move')
  await expect.poll(lines).toBe(3)
  document.querySelector<SVGElement>('[data-id="20-21"]')!.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  await expect.poll(() => sent('behavior/graph/select').at(-1)).toEqual({ view: 0, state: null, transitions: [40] })
})

test('a state is found by its name', async () => {
  const { sent } = await setup()
  const find = screen.getByRole('textbox', { name: 'HAVOK_GraphView_Find_Hint' })
  await expect.element(node('Turn')).toBeVisible()
  await find.fill('u')
  await expect.element(screen.getByText('1 / 1')).toBeVisible()
  await expect.element(node('Turn')).toHaveAttribute('aria-selected', 'true')
  await find.fill('e')
  await expect.element(screen.getByText('1 / 2')).toBeVisible()
  await screen.getByRole('button', { name: 'HAVOK_GraphView_Find_Next_TT' }).click()
  await expect.element(screen.getByText('2 / 2')).toBeVisible()
  await expect.poll(() => sent('behavior/graph/select').at(-1)).toMatchObject({ state: 21 })
})
