import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { projectApi } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { shell } from '$lib/shell'
import { shortcuts } from '$lib/shell/define'
import { EditorDock } from '$lib/shell/dock.svelte'
import { startShortcuts } from '$lib/shell/shortcuts.svelte'
import type { Destination, MapChoice } from '../../../bindings/ed-maptools/creation'
import type { Settings } from '../../../bindings/sb-settings/settings'
import words from '../../../../../assets/Localization/English/map-creation.json'
import Panel from '../../map/Panel.test.svelte'
import Create from './Create.svelte'
import './panels'

setTexts({
  ...Object.fromEntries(words.Entries.map(({ Key, Text }) => [Key, Text])),
  MAP_Target_Picker_Active_Map: 'Active: {0}',
  MAP_MassCreate_Target_Map_Header: 'Target map',
})

const first: MapChoice = {
  target: { view: 0, instance: 7, map: 9, version: 2 },
  name: 'm10',
  active: true,
  parts: [],
  regions: [],
}
const second: MapChoice = { ...first, name: 'm11', active: false, target: { ...first.target, map: 10 } }
const enemy: Destination = { kind: 'Part', class: 'Enemy', parent: null, file: null }
const player: Destination = { ...enemy, class: 'Player' }
const light: Destination = { kind: 'Light', class: 'Light', parent: 70, file: 'm10_0000.btl' }
const other: Destination = { ...light, parent: 71, file: 'm10_0001.btl' }
const combo = (name: RegExp) => page.getByRole('combobox', { name })
const option = (name: string | RegExp) => page.getByRole('option', { name, exact: true })
const button = (name: string) => page.getByRole('button', { name, exact: true })
let next = 4600

function setup(destinations: Destination[], settings: Partial<Settings> = {}) {
  const project = ++next
  const dock = new EditorDock('map', projectApi(project))
  dock.ready = true
  dock.panel = 'map/contents'
  const mock = mockBackend({
    'map/create/maps': () => [first],
    'map/create/targets': () => destinations,
    'map/create/blank': () => 42,
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      return null
    },
    'settings/keybinds': () => ({
      keys: [
        {
          id: 'MapEditor_Create_Map_Object',
          category: 'MapEditor',
          categoryTitle: '',
          title: '',
          help: '',
          hidden: false,
          defaults: [],
          bindings: [{ code: 'KeyI', key: 73, alt: true, ctrl: false, shift: false, text: 'Alt+I' }],
        },
      ],
      mouse: [],
    }),
  })
  const sent = () => mock.calls.filter((call) => call.name === 'map/create/blank').map((call) => call.args)
  const show = () => render(Panel, { of: Create, project })
  const shortcut = [...shortcuts.values()].find(({ id }) => id === 'MapEditor_Create_Map_Object')!
  const press = async () => shortcut.run(dock.context)
  return { dock, mock, sent, show, press }
}

test('Light stays selected with no BTL until the user picks a different type', async () => {
  const settings = { Toolbar_Create_Part: false, Toolbar_Create_Light: true }
  const { sent, show, press } = setup([enemy], settings)
  await show()
  await expect.element(page.getByText(/no BTL files loaded/)).toBeVisible()
  expect(button('Create Enemy').query()).toBeNull()
  await expect(press()).rejects.toThrow(/no BTL files loaded/)
  expect(sent()).toEqual([])
  await combo(/^Object type: Light/).click()
  await option('Part').click()
  await expect.element(button('Create Enemy')).toBeEnabled()
  expect(settings).toMatchObject({ Toolbar_Create_Part: true, Toolbar_Create_Light: false })
})

test('a sole BTL works without opening Create or selecting any map objects', async () => {
  const { sent, press } = setup([enemy, light], { Toolbar_Create_Light: true })
  await press()
  expect(sent()).toEqual([{ target: first.target, destination: light }])
})

test('multiple BTLs need an explicit choice and never reuse an old parent for a different file', async () => {
  const { sent, show, press, mock } = setup([enemy, light, other], { Toolbar_Create_Light: true })
  const panel = await show()
  await expect.element(page.getByText(/Choose a BTL file/)).toBeVisible()
  expect(button('Create Light').query()).toBeNull()
  await expect(press()).rejects.toThrow(/Choose a BTL file/)
  await combo(/^Subtype/).click()
  await option(/m10_0001.btl/).click()
  await expect.element(button('Create Light')).toBeEnabled()
  await panel.unmount()
  const target = { ...first.target, version: 3 }
  mock.use({ 'map/create/maps': () => [{ ...first, target }], 'map/create/targets': () => [other, light] })
  await press()
  mock.use({ 'map/create/targets': () => [light, { ...other, file: 'replacement.btl' }] })
  await expect(press()).rejects.toThrow(/Choose a BTL file/)
  expect(sent()).toEqual([{ target, destination: other }])
})

test('the configured key uses a deliberate subtype or a successful named button, even with the tool closed', async () => {
  const { dock, sent, show, press, mock } = setup([enemy, player])
  const current = vi.spyOn(shell, 'dock', 'get').mockReturnValue(dock)
  const stop = await startShortcuts()
  try {
    const panel = await show()
    await expect.element(page.getByText(/enable Alt\+I/)).toBeVisible()
    await expect(press()).rejects.toThrow(/Choose a subtype/)
    await button('Create Enemy').click()
    await expect.element(page.getByText(/Press Alt\+I/)).toBeVisible()
    await press()
    await combo(/^Subtype/).click()
    await option('Player').click()
    await panel.unmount()
    const key = (altKey: boolean) =>
      new KeyboardEvent('keydown', { code: 'KeyI', altKey, bubbles: true, cancelable: true })
    expect(document.body.dispatchEvent(key(false))).toBe(true)
    dock.panel = 'map/properties'
    expect(document.body.dispatchEvent(key(true))).toBe(true)
    dock.panel = 'map/viewport'
    expect(document.body.dispatchEvent(key(true))).toBe(false)
    await vi.waitFor(() =>
      expect(sent()).toEqual([enemy, enemy, player].map((destination) => ({ target: first.target, destination }))),
    )
    // A reopened view can reuse its slot but never its predecessor's chosen class.
    mock.use({ 'map/create/maps': () => [{ ...first, target: { ...first.target, instance: 8 } }] })
    await expect(press()).rejects.toThrow(/Choose a subtype/)
    expect(sent()).toHaveLength(3)
  } finally {
    stop()
    current.mockRestore()
  }
})

test('an explicit map stays pinned and an unloaded target cannot silently fall back to another map', async () => {
  const { sent, mock, show, press } = setup([enemy, player])
  mock.use({ 'map/create/maps': () => [first, second] })
  await show()
  await combo(/^Target map: Active: m10/).click()
  await option('m11').click()
  await expect.element(combo(/^Target map: m11/)).toBeVisible()
  await combo(/^Subtype/).click()
  await option('Player').click()
  await press()
  mock.use({ 'map/create/maps': () => [first] })
  await expect(press()).rejects.toThrow(/Choose a loaded map/)
  await combo(/^Target map: m11/).click()
  await option('Active: m10').click()
  await press()
  mock.use({ 'map/create/maps': () => [{ ...first, active: false }] })
  await expect(press()).rejects.toThrow(/Choose a loaded map/)
  expect(sent()).toEqual([second, first].map(({ target }) => ({ target, destination: player })))
})
