import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type Mock } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { newSettings } from '$lib/settings/testing'
import type { AnimationPanel as Panel, AnimationRow } from '../../../bindings/ed-preview/animations'
import type { AssetRow, ModelPreview, ShowPreviews } from '../../../bindings/ed-preview/model_previews'
import type { Settings } from '../../../bindings/sb-settings/settings'
import own from '../../../../../assets/Localization/English/core-preview-tools.json'
import others from '../../../../../../src/Smithbox.Data/Assets/Localization/English/Model-Editor-GUI-Tool-Window.json'
import { AnimationPanel, AssetBrowser, ModelPreviewGrid } from '..'
import { nearby } from '../pictures.svelte'
import Tool from './Tool.svelte'

setTexts(Object.fromEntries([...own.Entries, ...others.Entries].map(({ Key, Text }) => [Key, Text])))

const PNG = Uint8Array.from(
  atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='),
  (letter) => letter.charCodeAt(0),
).buffer

let mock: Mock
let settings: Settings
let panel: Panel
let rows: AnimationRow[]
let assets: AssetRow[]
let states: Record<string, ModelPreview>

beforeEach(async () => {
  await page.viewport(800, 700)
  settings = { ...newSettings(), Interface_Asset_Browser_Use_Previews: false, Interface_Model_Preview_Size: 160 }
  panel = {
    state: 'Ready',
    model: 'c2041',
    sharedFrom: 'c2000',
    playback: null,
    starting: 0,
    playing: 0,
    held: 0,
  }
  rows = [
    { name: 'a000_000000', isUnreadable: false },
    { name: 'a000_003000', isUnreadable: true },
    { name: 'A001_000000', isUnreadable: false },
  ]
  assets = Array.from({ length: 500 }, (_, index) => ({
    id: `aeg001_${String(index).padStart(3, '0')}`,
    alias: index === 1 ? 'Barrel' : '',
  }))
  states = {}
  mock = mockBackend({
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'viewport/animation': () => panel,
    'viewport/animation/list': () => rows,
    'viewport/animation/act': () => null,
    'preview/assets': ({ filter }) => assets.filter(({ id }) => id.includes(filter)),
    'preview/models/show': ({ models }) => models.map(({ id }) => states[id] ?? { state: 'pending' }),
    'preview/models/picture': () => PNG,
    'preview/models/clear': () => null,
  })
})

afterEach(() => {
  // A key instead of a text is one that nobody has written
  expect(document.body.innerHTML.match(/\b(PREVIEW|EDITOR_ModelPreview)_\w+/g)).toBeNull()
})

const calls = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
const actions = () => calls('viewport/animation/act').map((args) => (args as { action: unknown }).action)
const button = (name: string) => page.getByRole('button', { name, exact: true })
const option = (name: string | RegExp) => page.getByRole('option', { name, exact: true })
const tell = () => mock.emit({ kind: 'viewport-changed', viewport: 4, change: 'Animation' })
const shows = () => calls('preview/models/show') as ShowPreviews[]
const open = (shown: unknown, props: object) => render(Tool, { shown: shown as never, ...props })

const playing = (more: object = {}): Panel => ({
  ...panel,
  playing: 1,
  held: 2,
  playback: { animation: 0, time: 0.5, duration: 2, frame: 15, isPlaying: true, isLooping: true, speed: 1, ...more },
})

test('the panel says what there is to play', async () => {
  panel = { ...panel, state: 'Nothing', model: '', sharedFrom: null, starting: 3 }
  open(AnimationPanel, { viewport: 4 })
  await expect.element(page.getByText('Starting 3 more...')).toBeVisible()
  await expect.element(page.getByRole('status')).toHaveTextContent('Select an object to see its animations.')
  for (const [state, text] of [
    ['Loading', 'Loading animations...'],
    ['Failed', /could not be read/],
    ['Empty', 'This model has no animations.'],
  ] as const) {
    panel = { ...panel, state, model: 'c1000' }
    tell()
    await expect.element(page.getByText(text)).toBeVisible()
  }
  await expect.element(page.getByText('Model: c1000')).toBeVisible()
  expect(calls('viewport/animation/list')).toEqual([])
})

test('a click plays an animation', async () => {
  open(AnimationPanel, { viewport: 4 })
  await expect.element(page.getByText('Animations (3)')).toBeVisible()
  await expect.element(page.getByText('Shared from c2000.')).toBeVisible()
  await expect.element(option('a000_003000 (unreadable)')).toBeVisible()
  await page.getByRole('textbox', { name: 'Filter...' }).fill('A001')
  await expect.element(option(/a000/)).not.toBeInTheDocument()
  // Its number is that of the whole list
  await option('A001_000000').click()
  await expect.poll(actions).toEqual([{ kind: 'Play', value: 2 }])
  await page.getByRole('textbox', { name: 'Filter...' }).fill('')
  panel = playing({ animation: 2 })
  tell()
  await expect.element(option('A001_000000')).toHaveAttribute('aria-selected', 'true')
  page.getByRole('listbox').element().focus()
  await userEvent.keyboard('{ArrowUp}')
  await expect.poll(() => actions().at(-1)).toEqual({ kind: 'Play', value: 1 })
})

test('what plays can be moved, held and stopped', async () => {
  panel = playing()
  open(AnimationPanel, { viewport: 4 })
  await expect.element(page.getByText('0.50 / 2.00 s (frame 15)')).toBeVisible()
  await expect.element(page.getByText('Playing on 1 entity, 2 held in a pose.')).toBeVisible()
  // Nothing tells of the time
  panel = playing({ time: 1.25, frame: 37 })
  await expect.element(page.getByText('1.25 / 2.00 s (frame 37)')).toBeVisible()
  const listed = calls('viewport/animation/list').length
  await button('Pause').click()
  await page.getByRole('checkbox', { name: 'Loop' }).click()
  await expect.poll(actions).toEqual([
    { kind: 'SetPlaying', value: false },
    { kind: 'SetLooping', value: false },
  ])
  panel = playing({ isPlaying: false })
  tell()
  await expect.element(button('Play')).toBeVisible()
  const slider = page.getByRole('slider', { name: 'Time' }).element() as HTMLInputElement
  slider.value = '1.5'
  slider.dispatchEvent(new Event('input', { bubbles: true }))
  await expect.element(page.getByText(/^1\.50 \/ 2\.00 s/)).toBeVisible()
  await expect.poll(() => actions().at(-1)).toEqual({ kind: 'Seek', value: 1.5 })
  slider.dispatchEvent(new Event('change', { bubbles: true }))
  const speed = page.getByRole('textbox', { name: 'Speed' })
  await speed.fill('0.5')
  await userEvent.tab()
  await expect.poll(() => actions().at(-1)).toEqual({ kind: 'SetSpeed', value: 0.5 })
  await button('Stop').click()
  await expect.poll(() => actions().at(-1)).toEqual({ kind: 'Stop' })
  await button('Stop All').click()
  await expect.poll(() => actions().at(-1)).toEqual({ kind: 'StopAll' })
  // It is still, so it isn't asked for again and again. The list never was.
  const asked = calls('viewport/animation').length
  await new Promise((done) => setTimeout(done, 350))
  expect(calls('viewport/animation').length).toBe(asked)
  expect(calls('viewport/animation/list').length).toBe(listed)
})

test('assets are listed by name', async () => {
  const activate = vi.fn()
  open(AssetBrowser, { hint: 'Double-click it', onactivate: activate })
  await expect.element(page.getByText('Double-click it')).toBeVisible()
  await expect.element(option(/aeg001_001.*Barrel/)).toBeVisible()
  await option('aeg001_002').dblClick()
  expect(activate.mock.calls).toEqual([[{ id: 'aeg001_002', alias: '' }]])
  await expect.element(option('aeg001_002')).toHaveAttribute('aria-selected', 'true')
  await userEvent.keyboard('{End}{Enter}')
  await expect.poll(() => activate.mock.calls[1]).toEqual([{ id: 'aeg001_499', alias: '' }])
  await expect.element(option('aeg001_499')).toBeVisible()
  await page.getByRole('textbox', { name: 'Assets' }).fill('_49')
  await expect.element(option('aeg001_490')).toBeVisible()
  await page.getByRole('textbox', { name: 'Assets' }).fill('nothing')
  await expect.element(page.getByText('No asset matches the filter.')).toBeVisible()
  expect(shows()).toEqual([])
})

test('assets are shown as pictures', async () => {
  states = {
    aeg001_000: { state: 'ready', number: 1 },
    aeg001_001: { state: 'unavailable', reason: 'It is empty' },
  }
  const freed = vi.spyOn(URL, 'revokeObjectURL')
  const activate = vi.fn()
  const { unmount } = await open(AssetBrowser, { hint: '', onactivate: activate })
  await button('3D Previews').click()
  await expect.element(button('3D Previews')).toHaveAttribute('aria-pressed', 'true')
  await expect.element(option('aeg001_000')).toBeVisible()
  await vi.waitFor(() => expect(option('aeg001_000').element().querySelector('img')).not.toBeNull())
  await expect.element(option(/^No Preview aeg001_001/)).toBeVisible()
  await expect.element(option(/^Loading... aeg001_002/)).toBeVisible()
  // Those on screen first, then the 50 after them
  const { browser, models } = shows().at(-1)!
  expect(models[0]).toEqual({ id: 'aeg001_000', kind: 'Asset' })
  expect(models.length).toBeGreaterThan(55)
  expect(models.length).toBeLessThan(70)

  // One that is there now, and one that was drawn again
  states['aeg001_002'] = { state: 'ready', number: 2 }
  states['aeg001_000'] = { state: 'ready', number: 3 }
  const before = calls('preview/models/picture').length
  mock.emit({ kind: 'previews-changed', project: 1 })
  await expect.poll(() => calls('preview/models/picture').length).toBe(before + 2)
  await expect.poll(() => freed.mock.calls.length).toBe(1)
  await button('Refresh').click()
  await expect.poll(() => calls('preview/models/clear').length).toBe(1)

  // Three in a line
  await option(/aeg001_001$/).click()
  await userEvent.keyboard('{ArrowRight}{ArrowDown}{Enter}')
  const picked = activate.mock.calls[0]![0].id
  expect(
    option(new RegExp(`${picked}$`))
      .element()
      .getBoundingClientRect().top,
  ).toBeGreaterThan(
    option(/aeg001_002$/)
      .element()
      .getBoundingClientRect().top,
  )
  // Far away, the first ones are let go
  await userEvent.keyboard('{End}')
  await expect.element(option(/aeg001_499$/)).toBeVisible()
  await expect.poll(() => freed.mock.calls.length).toBe(3)
  // The size is kept in the settings
  await page.getByRole('textbox', { name: 'Preview Size' }).fill('1000')
  await userEvent.tab()
  await expect.poll(() => settings.Interface_Model_Preview_Size).toBe(512)
  await unmount()
  await expect.poll(() => shows().at(-1)).toEqual({ browser, models: [] })
  freed.mockRestore()
})

test('it says why there are no pictures', async () => {
  let isBroken = true
  mock.use({
    'preview/models/show': ({ models }) => {
      if (isBroken) throw new ApiError({ code: 'Invalid', message: 'No graphics card', details: null })
      return models.map(() => ({ state: 'pending' as const }))
    },
  })
  open(ModelPreviewGrid, { entries: [{ id: 'c1000', kind: 'Character' }], label: 'Models', onactivate: vi.fn() })
  await expect.element(page.getByText('No graphics card')).toBeVisible()
  isBroken = false
  await page.getByRole('button', { name: 'EDITOR_Fault_Retry' }).click()
  await expect.element(page.getByText('No graphics card')).not.toBeInTheDocument()
})

test('pieces of maps are asked for with their map', async () => {
  const entries = [
    { id: 'm001', kind: 'MapPiece' as const, map: 'm10_00_00_00', alias: 'Wall' },
    { id: 'm002', kind: 'MapPiece' as const, map: 'm10_00_00_00' },
  ]
  open(ModelPreviewGrid, { entries, label: 'Pieces', onactivate: vi.fn() })
  await expect.poll(() => shows().at(-1)?.models).toEqual(entries.map(({ id, kind, map }) => ({ id, kind, map })))
})

test('what is near comes from both sides', () => {
  const all = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
  expect(nearby(all, 4, 6, 2)).toEqual([4, 5, 6, 3, 7, 2])
  expect(nearby(all, 0, 2, 50)).toEqual(all)
  expect(nearby(all, 0, 0)).toEqual([])
})
