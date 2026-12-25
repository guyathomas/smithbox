import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { ExportReport, PlayerInfo, SoundOverview } from '../../bindings/ed-sound/backend'
import type { SoundPanel, SoundProperties } from '../../bindings/ed-sound/ui'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { openTools } from '$lib/shell/state.svelte'
import Panel from './Panel.test.svelte'
import './tools/panels'
import Search from './tools/Search.svelte'
import BankList from './ui/BankList.svelte'
import './ui/panels'
import Player from './ui/Player.svelte'
import Properties from './ui/Properties.svelte'
import { formatTime } from './ui/shared.svelte'
import SoundList from './ui/SoundList.svelte'

setTexts({
  SOUND_Export_Bank_Wav: 'Export All ({0})',
  SOUND_Export_Visible_Wav: 'Export Listed ({0})',
  SOUND_Export_Event_Wav: 'Export Event ({0})',
  SOUND_Export_Result_Failed: '{0}: {1} of {2}, {3} failed',
  SOUND_Export_Cancelled: '{0} cancelled',
  SOUND_Edits_Pending: '{0} replaced, {1} files',
  SOUND_Search_Results_Header: 'Results ({0})',
  SOUND_Properties_More: 'and {0} more',
})

const none = { text: '', exact: false }
const panel: SoundPanel = {
  bank: {
    id: 10,
    name: 'cs_main',
    alias: null,
    path: '/cs_main.bnk',
    isWwise: true,
    state: 'Read',
    error: null,
    hasEvents: true,
    soundCount: 2,
    eventCount: 2,
  },
  sound: 100,
  event: null,
  eventName: null,
  eventSounds: 0,
  tab: 'Sounds',
  toPlay: 100,
  playOnly: true,
  searches: { banks: none, sounds: none, events: none },
  isFolded: false,
  bankCount: 2,
  isWwise: true,
  find: null,
  docs: [1, 2],
  version: 1,
}
const player: PlayerInfo = {
  state: 'Stopped',
  sound: null,
  name: null,
  position: 0,
  duration: 0,
  decoded: 0,
  isLooping: false,
  volume: 0.8,
  error: null,
}
const overview: SoundOverview = {
  list: 1,
  edits: 2,
  player: 3,
  isWwise: true,
  canEdit: true,
  bankCount: 2,
  streamedCount: 0,
  editCount: 0,
  filesToSave: null,
  decoderError: null,
}

let project = 900
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  const lists = fakeLists({
    'sound/banks': [
      { id: 900, cells: ['cs (2)'], heading: true, open: true },
      { id: 10, cells: ['cs_main', '', '/cs_main.bnk', '*', '', '/cs_main.bnk', 'Wwise'], depth: 1 },
      { id: 11, cells: ['cs_c3250', 'Boss', '/cs_c3250.bnk', '', 'Broken', '/cs_c3250.bnk', 'Wwise'], depth: 1 },
    ],
    'sound/sounds': [
      {
        id: 100,
        cells: [
          '0',
          '1',
          'c325_01',
          '',
          'Roar',
          '0:01.5',
          'Opus',
          'Streamed',
          'Reverted',
          'a.wav',
          '325',
          '77',
          '/wem/77.wem',
          '1',
        ],
      },
      { id: 101, cells: ['1', '', '555', '(empty)', '', '', 'Vorbis', 'In bank', '', '', '', '555', '', ''] },
    ],
    'sound/events': [
      { id: 200, cells: ['0', '', 'Play_c325', 'Guess', 'Roar', 'Play', '3', '', '2', '325', '4711'] },
      { id: 201, cells: ['1', '', '123', 'Unknown', '', 'Stop', 'other bank', 'Held by another', '0', '', '123'] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'sound/view': () => panel,
    'sound/view/read': () => null,
    'sound/files/status-version': () => 0,
    'sound/player': () => player,
    'sound/overview': () => overview,
    'settings/get': () => ({}),
    ...more,
  })
  const page = await render(Panel, { of, project: ++project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { page, mock, sent }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('times as in the lists', () => {
  expect([0, 1.29, 59.99, 62.5, 3600, 36_061].map(formatTime)).toEqual([
    '0:00.0',
    '0:01.2',
    '0:59.9',
    '1:02.5',
    '1:00:00',
    '10:01:01',
  ])
})

test('a bank is read once it is shown', async () => {
  const unread = { ...panel, bank: { ...panel.bank!, state: 'NotRead' as const } }
  const { page, sent } = await setup(BankList, { 'sound/view': () => unread, 'sound/view/fold': () => null })
  await vi.waitFor(() => expect(sent('sound/view/read')).toEqual([{ view: 0 }]))
  await expect.element(page.getByRole('treeitem', { name: /cs_main/ })).toHaveTextContent('cs_main *')
  await expect
    .element(page.getByRole('treeitem', { name: /cs_c3250/ }))
    .toHaveTextContent('cs_c3250 Boss SOUND_Banks_Failed')
  await page.getByRole('button', { name: 'SOUND_Cog_Collapse_All' }).click()
  expect(sent('sound/view/fold')).toEqual([{ view: 0, row: null, open: false }])
})

test('a bank is exported, one export at a time', async () => {
  let end = (_: ExportReport | null) => {}
  const { page, sent } = await setup(BankList, { 'sound/export': () => new Promise((done) => (end = done)) })
  const button = page.getByRole('button', { name: 'SOUND_Cog_Export_Bank_Wem' })
  await button.click()
  await vi.waitFor(() => expect(sent('sound/export')).toEqual([{ what: { kind: 'Bank', bank: 10 }, format: 'Wem' }]))
  await expect.element(button).toHaveAttribute('aria-disabled', 'true')
  end(null)
  await expect.element(button).not.toHaveAttribute('aria-disabled', 'true')
  // A broken one can't be
  await page.getByRole('treeitem', { name: /cs_c3250/ }).click({ button: 'right' })
  await expect.element(item('SOUND_Export_Bank_All_Wav')).toHaveAttribute('aria-disabled', 'true')
})

test('sounds are played and put back', async () => {
  const { page, sent } = await setup(SoundList, {
    'sound/play': () => player,
    'sound/pause': () => player,
    'sound/revert': () => null,
  })
  const row = page.getByRole('option', { name: /c325_01/ })
  await expect.element(row).toHaveTextContent('> 0 * c325_01 Roar 0:01.5 Opus Streamed')
  await row.dblClick()
  await vi.waitFor(() => expect(sent('sound/play')).toEqual([100]))
  await userEvent.keyboard(' ')
  await vi.waitFor(() => expect(sent('sound/pause')).toHaveLength(1))
  await row.click({ button: 'right' })
  await expect.element(item('SOUND_Replace_Discard')).toBeVisible()
  await item('SOUND_Revert_Vanilla').click()
  const history = { editor: 'sound', view: 0 }
  await vi.waitFor(() => expect(sent('sound/revert')).toEqual([{ history, sound: 100 }]))
  // An empty one has nothing to hear and nothing of its own
  await page.getByRole('option', { name: /555/ }).click({ button: 'right' })
  await expect.element(item('SOUND_Action_Play')).toHaveAttribute('aria-disabled', 'true')
  await expect.element(item('SOUND_Revert_Vanilla')).not.toBeInTheDocument()
})

test('what a search leaves is exported', async () => {
  const { page, sent } = await setup(SoundList, {
    'sound/view': () => ({ ...panel, searches: { ...panel.searches, sounds: { text: 'c3', exact: false } } }),
    'sound/view/listed': () => [100],
    'sound/export': () => null,
  })
  await expect.element(page.getByRole('option', { name: /c325_01/ })).toBeVisible()
  await page.getByRole('button', { name: /Export Listed/ }).click()
  const what = { kind: 'Sounds', sounds: [100] }
  await vi.waitFor(() => expect(sent('sound/export')).toEqual([{ what, format: 'Wav' }]))
})

test('the events of a bank', async () => {
  const { page, sent } = await setup(SoundList, {
    'sound/view': () => ({ ...panel, tab: 'Events', event: 200, eventName: 'Play_c325', eventSounds: 2 }),
    'sound/play-event': () => player,
    'sound/view/play-only': () => null,
    'sound/view/tab': () => null,
  })
  await expect.element(page.getByRole('option', { name: /Play_c325/ })).toHaveTextContent('0 Play_c325 ? Roar Play 3')
  await userEvent.click(page.getByRole('option', { name: /Play_c325/ }))
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('sound/play-event')).toEqual([200]))
  await page.getByRole('option', { name: /other bank/ }).click({ button: 'right' })
  await expect.element(item('Export Event (0)')).toHaveAttribute('aria-disabled', 'true')
  await userEvent.keyboard('{Escape}')
  await page.getByRole('checkbox', { name: 'SOUND_Events_Play_Only' }).click()
  await vi.waitFor(() => expect(sent('sound/view/play-only')).toEqual([{ view: 0, on: false }]))
  await page.getByRole('tab', { name: 'SOUND_Tab_Sounds (2)' }).click()
  await vi.waitFor(() => expect(sent('sound/view/tab')).toEqual([{ view: 0, tab: 'Sounds' }]))
})

test('the player counts on and seeks', async () => {
  let info: PlayerInfo = { ...player, state: 'Playing', sound: 100, name: 'c325_01', position: 1, duration: 60 }
  const { page, mock, sent } = await setup(Player, {
    'sound/player': () => info,
    'sound/pause': () => info,
    'sound/seek': (to) => (info = { ...info, state: 'Paused', position: to }),
    'sound/set-volume': (volume) => (info = { ...info, volume }),
  })
  await expect.element(page.getByRole('status')).toHaveTextContent('SOUND_Player_State_Playing c325_01')
  await expect.element(page.getByText(/^0:01\.[3-9] \/ 1:00\.0$/)).toBeVisible()
  await page.getByRole('button', { name: 'SOUND_Player_Pause' }).click()
  expect(sent('sound/pause')).toHaveLength(1)

  await page.getByRole('slider', { name: 'SOUND_Player_Position' }).fill('30')
  await vi.waitFor(() => expect(sent('sound/seek')).toEqual([30]))
  mock.emit({ kind: 'doc-changed', project, docs: [3], version: 5, cause: { kind: 'Edit' } } as never)
  await expect.element(page.getByText('0:30.0 / 1:00.0')).toBeVisible()
  await page.getByRole('slider', { name: /SOUND_Player_Volume/ }).fill('25')
  await vi.waitFor(() => expect(sent('sound/set-volume').at(-1)).toBe(0.25))
  await expect.element(page.getByText('25%')).toBeVisible()
})

test('Play starts the selected sound instead of another', async () => {
  const other: PlayerInfo = { ...player, state: 'Playing', sound: 55, name: 'other', duration: 9 }
  const { page, sent } = await setup(Player, { 'sound/player': () => other, 'sound/play': () => other })
  await page.getByRole('button', { name: 'SOUND_Player_Play' }).click()
  await vi.waitFor(() => expect(sent('sound/play')).toEqual([100]))
})

test('the replaced sounds and what a save writes', async () => {
  let files: string[] | null = null
  const { page, mock, sent } = await setup(Player, {
    'sound/overview': () => ({ ...overview, editCount: 2, filesToSave: files }),
    'sound/find-edited-banks': () => {
      files = ['a.bnk', 'b.bnk', 'c.wem']
      return null
    },
  })
  await vi.waitFor(() => expect(sent('sound/find-edited-banks')).toHaveLength(1))
  mock.emit({ kind: 'doc-changed', project, docs: [2], version: 5, cause: { kind: 'Edit' } } as never)
  await expect.element(page.getByText('2 replaced, 3 files')).toBeVisible()
})

test('an export in the player', async () => {
  const { exportSounds, sharedOf } = await import('./ui/shared.svelte')
  const { projectApi } = await import('$lib/api')
  let end = (_: ExportReport | null) => {}
  const opened: string[] = []
  const { page } = await setup(Player, {
    'sound/export': () => new Promise((done) => (end = done)),
    'platform/open-folder': (folder) => (opened.push(folder), null),
  })
  const done = exportSounds(projectApi(project), 'cs_main', { kind: 'Bank', bank: 10 }, 'Wav')
  await expect.element(page.getByRole('progressbar')).toBeVisible()
  end({ folder: '/out/cs_main', total: 3, done: 2, failed: 1, firstError: '555: Broken' })
  await done
  await expect.element(page.getByText('cs_main: 2 of 3, 1 failed')).toBeVisible()
  await expect.element(page.getByText('555: Broken')).toBeVisible()
  await page.getByRole('button', { name: 'SOUND_Export_Open_Folder' }).click()
  await vi.waitFor(() => expect(opened).toEqual(['/out/cs_main']))
  await page.getByRole('button', { name: 'SOUND_Export_Dismiss' }).click()
  await expect.element(page.getByText('555: Broken')).not.toBeInTheDocument()

  // One that is cancelled
  const second = exportSounds(projectApi(project), 'cs_main', { kind: 'Bank', bank: 10 }, 'Wav')
  await expect.element(page.getByRole('progressbar')).toBeVisible()
  sharedOf(project).exporting.cancel()
  await second
  await expect.element(page.getByText('cs_main cancelled')).toBeVisible()
})

test('properties, the alias and what the decoder says', async () => {
  const properties: SoundProperties = {
    bank: [{ name: 'Path', value: '/cs_main.bnk' }],
    shown: 'Sounds',
    facts: [{ name: 'Codec', value: 'Opus' }],
    links: [{ id: 200, text: 'Play_c325', canPlay: true }],
    more: 4,
    alias: { number: '325', name: 'Roar' },
    decoder: null,
    decoderError: null,
  }
  const { page, sent } = await setup(Properties, {
    'sound/properties': () => properties,
    'sound/view/info': () => null,
    'sound/set-alias': () => ({ saved: [], failed: [], warnings: [] }),
    'sound/view/go': () => null,
    'platform/write-clipboard': () => null,
  })
  await expect.element(page.getByText('Opus')).toBeVisible()
  await expect.element(page.getByText('and 4 more')).toBeVisible()
  await vi.waitFor(() => expect(sent('sound/view/info')).toEqual([{ view: 0 }]))
  await page.getByText('Opus').click({ button: 'right' })
  await item('PROPS_Copy_Value').click()
  await page.getByRole('button', { name: 'Play_c325' }).click()
  await vi.waitFor(() => expect(sent('sound/view/go')).toEqual([{ view: 0, id: 200 }]))

  const alias = page.getByRole('textbox')
  await alias.fill('Growl')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('sound/set-alias')).toEqual([{ number: '325', name: 'Growl' }]))
  await page.getByRole('button', { name: 'SOUND_Alias_Clear' }).click()
  await vi.waitFor(() => expect(sent('sound/set-alias').at(-1)).toEqual({ number: '325', name: '' }))
})

test('a link searches in every bank, and a result opens its event', async () => {
  const find = { text: '806100', number: 1 }
  const list = await setup(BankList, { 'sound/view': () => ({ ...panel, find }) })
  await vi.waitFor(() => expect(openTools.get('sound')).toBe('sound/search'))
  await list.page.unmount()

  const { sharedOf } = await import('./ui/shared.svelte')
  const event = {
    event: 'Play_s000806100',
    alias: 'Bell',
    bank: 10,
    bankName: 'cs_main',
    bankAlias: null,
    bankPath: '/cs_main.bnk',
    label: '',
    link: 'sound/event/|cs_main.bnk/Play_s000806100',
  }
  const { page, sent } = await setup(Search, { 'sound/search': () => [event], 'project/navigate': () => null })
  await expect.element(page.getByText('SOUND_Search_Empty')).toBeVisible()
  sharedOf(project).query = '806100'
  await expect.element(page.getByText('Results (1)')).toBeVisible()
  expect(sent('sound/search')).toEqual(['806100'])
  await page.getByRole('button', { name: 'Play_s000806100' }).dblClick()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual([event.link, `${event.link}/play`]))
})
