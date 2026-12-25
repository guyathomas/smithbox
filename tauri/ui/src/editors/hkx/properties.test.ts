import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps, type FakeRow } from '$lib/props/testing'
import type { HavokViewInfo } from '../../bindings/ed-havok/editor_ui'
import type { HavokPropertiesInfo } from '../../bindings/ed-havok/properties_ui'
import Panel from './Panel.test.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'

setTexts({ HAVOK_Properties_Free_ID: 'Set to Free ID' })

const nothing = () => null
const clip: HavokPropertiesInfo = {
  target: { source: 'havok/object', objects: [7], view: 0 },
  class: 'hkbClipGenerator',
  binder: 'c2010',
  file: 'c9997.hkx',
  path: 'Behaviors/c9997.hkx',
  isUnsaved: false,
  error: null,
  unread: null,
  search: '',
  exact: false,
  docs: [7],
}
const nothingShown: HavokViewInfo = {
  category: 'Character',
  binder: null,
  file: null,
  picked: [],
  compressed: 0,
  hidden: 0,
  error: null,
  asked: null,
  canPaste: false,
  jumps: 0,
  needsStatuses: false,
  compressions: [],
  index: null,
}
const type = { kind: 'Custom', name: 'havok/type', data: { type: 'hkInt16', shown: false } } as const
const custom = (name: string, data: unknown) => ({ kind: 'Custom', name, data }) as const
const index = (of: object) =>
  custom('havok/index', {
    role: 'State',
    value: '0',
    text: 'Locomotion',
    tip: 'The State',
    tone: 'name',
    link: null,
    ...of,
  })
const rows = (): FakeRow[] => [
  {
    path: '#name',
    label: 'Community Name',
    widget: { kind: 'Custom', name: 'havok/name', data: { file: 21, object: 'a000_000000', name: 'Idle' } },
    value: ['Idle'],
  },
  {
    path: 'm_startStateId',
    help: 'Where it begins',
    widget: { kind: 'Number', step: 1 },
    value: ['0'],
    decorations: [type, index({ options: 'State/7' })],
  },
  {
    path: 'm_eventId',
    widget: { kind: 'Number', step: 1 },
    value: ['99'],
    decorations: [type, index({ role: 'Event', text: 'Missing Event (99)', tone: 'missing', options: null })],
  },
  {
    path: 'm_animationInternalId',
    widget: { kind: 'Number', step: 1 },
    value: ['2'],
    decorations: [type, custom('havok/free-id', { free: 18 })],
  },
]

let project = 1900
async function setup(info: Partial<HavokPropertiesInfo> = {}, more: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const props = fakeProps({ 7: rows() })
  const state = { info: { ...clip, ...info } }
  const mock = mockBackend({
    ...props.handlers,
    'havok/properties/info': () => state.info,
    'havok/view/info': () => nothingShown,
    'settings/get': () => ({}),
    ...more,
  })
  const id = ++project
  await render(Panel, { of: Properties, project: id, panel: 'hkx/properties' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = () => mock.emit({ kind: 'view-changed', project: id, editor: 'hkx', view: 0, change: 'Filter' })
  return { mock, props, state, sent, changed }
}

test('the file and the class are over the fields', async () => {
  const { state, changed } = await setup()
  await expect.element(screen.getByText('c2010 / c9997.hkx')).toBeVisible()
  await expect.element(screen.getByText('hkbClipGenerator')).toBeVisible()
  await expect.element(screen.getByText('Missing Event (99)')).toBeVisible()
  state.info = { ...clip, isUnsaved: true }
  changed()
  await expect.element(screen.getByText('c2010 / c9997.hkx*')).toBeVisible()
  // The types aren't shown, but the menu has them
  expect(screen.getByText('hkInt16').elements()).toHaveLength(0)
})

test('without a file it says what is missing', async () => {
  const none = { docs: [], target: null, class: null, binder: null, file: null, path: null }
  const { state, changed } = await setup(none)
  await expect.element(screen.getByText('HAVOK_PropertyView_No_Source_File_Selected')).toBeVisible()
  state.info = { ...clip, ...none, error: { code: 'Invalid', message: 'damaged', details: null } }
  changed()
  await expect.element(screen.getByText('damaged')).toBeVisible()
})

test('a state is picked by its name', async () => {
  const options = [
    { value: '0', label: '0: Locomotion' },
    { value: '3', label: '3: Attack' },
  ]
  const { sent, props } = await setup({}, { 'props/options': () => options })
  await screen.getByRole('combobox', { name: /^State/ }).click()
  await screen.getByText('3: Attack').click()
  await expect.poll(() => props.sent.at(-1)?.edit).toEqual({ kind: 'Set', path: 'm_startStateId', text: ['3'] })
  expect(sent('props/options')).toEqual([{ source: 'havok/object', name: 'State/7' }])
})

test('a clip gets the next free number', async () => {
  const { props } = await setup()
  await screen.getByRole('button', { name: 'Set to Free ID' }).click()
  await expect.poll(() => props.sent.at(-1)?.edit).toEqual({ kind: 'Set', path: 'm_animationInternalId', text: ['18'] })
})

test('a community name is saved when its field is left', async () => {
  const { sent } = await setup({}, { 'havok/properties/name': nothing })
  const name = screen.getByRole('textbox', { name: 'HAVOK_Properties_Community_Name' })
  await expect.element(name).toHaveValue('Idle')
  await name.fill('Standing')
  expect(sent('havok/properties/name')).toEqual([])
  await userEvent.tab()
  await expect
    .poll(() => sent('havok/properties/name'))
    .toEqual([{ file: 21, object: 'a000_000000', name: 'Standing' }])
})

test('what is missing for a file is read once, also when that fails', async () => {
  const { sent, changed, state } = await setup(
    { unread: 21 },
    {
      'havok/properties/load': () => {
        throw new ApiError({ code: 'Invalid', message: 'no game file', details: null })
      },
    },
  )
  await expect.element(screen.getByText('no game file')).toBeVisible()
  changed()
  await expect.poll(() => sent('havok/properties/info').length).toBeGreaterThan(1)
  expect(sent('havok/properties/load')).toEqual([{ editor: 'hkx', view: 0 }])
  state.info = { ...clip, unread: 22 }
  changed()
  await expect.poll(() => sent('havok/properties/load')).toHaveLength(2)
})

test('fields are searched, and their texts copied', async () => {
  const { sent } = await setup({}, { 'havok/properties/search': nothing, 'platform/write-clipboard': nothing })
  await screen.getByRole('textbox', { name: 'HAVOK_UI_Search' }).fill('val:3')
  await expect
    .poll(() => sent('havok/properties/search').at(-1))
    .toEqual({ editor: 'hkx', view: 0, text: 'val:3', exact: false })
  for (const [text, copied] of [
    ['Type', 'hkInt16'],
    ['Description', 'Where it begins'],
  ]) {
    await screen.getByText('m_startStateId').click({ button: 'right' })
    await screen.getByText(`HAVOK_PropertyView_Context_Action_Copy_${text}`).click()
    await expect.poll(() => sent('platform/write-clipboard').at(-1)).toEqual(copied)
  }
})
