import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { CharacterReloaderInfo, GameLinkInfo } from '../../../bindings/sb-process/game_link'
import { CharacterReloader, LinkState, WorldActions } from '..'
import Tool from './Tool.svelte'

setTexts({
  GAMELINK_World_Reload: 'Reload World',
  GAMELINK_World_Running: 'Reloading the world...',
  GAMELINK_World_No_Save_Warning: 'Progress is lost',
  GAMELINK_World_Reload_TT: 'Saves first',
  GAMELINK_World_Reload_No_Save_TT: 'Not saved first',
  GAMELINK_QuitOut: 'Quit Out',
  GAMELINK_QuitOut_Running: 'Quitting out...',
  MAP_WorldReloader_Busy: 'Busy with another tool',
  COMMON_CharacterReloader_Not_Supported: 'Not for this game',
  COMMON_CharacterReloader_Inclusion_List_Header: 'Characters to Reload',
  COMMON_CharacterReloader_Inclusion_Toggle_All_TT: 'All',
  COMMON_CharacterReloader_Inclusion_Clear_All_TT: 'None',
  COMMON_CharacterReloader_Reload_Characters: 'Reload Characters',
  COMMON_CharacterReloader_Reload_Running: 'Reloading characters...',
  COMMON_CharacterReloader_Detect_File_Changes: 'Enable File Watcher',
  COMMON_CharacterReloader_Error_No_Characters_Enabled: 'No characters are included.',
})

const LINK = 7
const RELOADER = 8
const eldenRing: GameLinkInfo = {
  available: true,
  supported: true,
  state: 'NotRunning',
  message: 'Not connected yet.',
  activity: null,
  offersWorldReload: true,
  worldReloadSaves: true,
  offersQuitOut: true,
  lastWorldReload: null,
  lastQuitOut: null,
  version: 1,
  docs: [LINK],
}
const refused = (message: string) => new ApiError({ code: 'Refused', message, details: null })

/** Shows a component beside a link that `change` changes as Rust would. */
async function setup<P extends Record<string, unknown>>(
  shown: Component<P>,
  props: P,
  first: Partial<GameLinkInfo> = {},
  more: MockHandlers = {},
) {
  let info = { ...eldenRing, ...first }
  const mock = mockBackend({ 'game-link/state': () => info, ...more })
  const page = await render(Tool, { shown: shown as Component<Record<string, unknown>>, ...props })
  const changed = (doc: number, version: number) =>
    mock.emit({ kind: 'doc-changed', project: 1, cause: { kind: 'Replace' }, version, docs: [doc], ids: 'All' })
  const change = (next: Partial<GameLinkInfo>) => {
    info = { ...info, ...next, version: info.version + 1 }
    changed(LINK, info.version)
  }
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const calls = (name: string) => mock.calls.filter((call) => call.name === name)
  return { page, mock, change, changed, button, calls }
}

test('the state follows the events and is asked for only then', async () => {
  const { page, change, calls } = await setup(LinkState, {})
  const line = page.getByRole('status')
  await expect.element(line).toHaveTextContent('Not connected yet.')
  await expect.element(line).not.toHaveClass('failure')
  // Once more when the events are connected
  const before = calls('game-link/state').length
  change({ state: 'Failed', message: 'Access denied' })
  await expect.element(line).toHaveTextContent('Access denied')
  await expect.element(line).toHaveClass('failure')
  await new Promise((resolve) => setTimeout(resolve, 300))
  expect(calls('game-link/state')).toHaveLength(before + 1)
})

test('a state that cannot be read shows why', async () => {
  const fails: MockHandlers = {
    'game-link/state': () => {
      throw refused('The offsets are damaged')
    },
  }
  for (const shown of [LinkState, WorldActions] as Component<Record<string, unknown>>[]) {
    const { page } = await setup(shown, {}, {}, fails)
    await expect.element(page.getByRole('alert')).toMatchTextContent('The offsets are damaged')
    await page.unmount()
  }
  const { page, button } = await characters({}, fails)
  await expect.element(page.getByRole('alert')).toMatchTextContent('The offsets are damaged')
  await expect.element(button('Reload Characters')).toHaveAttribute('aria-disabled', 'true')
})

test("a tool's own problem shows only while the game is connected", async () => {
  const problem = { message: 'The materials were not found', isFailure: true }
  const { page, change } = await setup(LinkState, { problem })
  const line = page.getByRole('status')
  await expect.element(line).toHaveTextContent('Not connected yet.')
  change({ state: 'Attached', message: 'Connected' })
  await expect.element(line).toHaveTextContent(problem.message)
  await expect.element(line).toHaveClass('failure')
})

test('reloading the world: what runs, that nothing else can start, and how it ended', async () => {
  let end = () => {}
  const { page, button, change, calls } = await setup(
    WorldActions,
    {},
    {},
    {
      'game-link/reload-world': () => new Promise<null>((resolve) => (end = () => resolve(null))),
    },
  )
  await expect.element(button('Reload World')).toBeVisible()
  // The map editor's tool has only the one
  await expect.element(button('Quit Out')).not.toBeInTheDocument()
  await expect.element(page.getByText('Progress is lost')).not.toBeInTheDocument()

  await button('Reload World').click()
  await vi.waitFor(() => expect(calls('game-link/reload-world')).toHaveLength(1))
  change({ activity: 'ReloadingWorld' })
  await expect.element(page.getByText('Reloading the world...')).toBeVisible()
  await expect.element(button('Reload World')).toHaveAttribute('aria-disabled', 'true')
  await button('Reload World').click({ force: true })

  change({ activity: null, lastWorldReload: 'Saved; reloading the world.' })
  end()
  await expect.element(page.getByText('Saved; reloading the world.')).toBeVisible()
  await expect.element(button('Reload World')).not.toHaveAttribute('aria-disabled')
  expect(calls('game-link/reload-world')).toHaveLength(1)
})

test('a double click starts one reload', async () => {
  let end = () => {}
  const { button, calls } = await setup(
    WorldActions,
    { quitOut: true },
    {},
    { 'game-link/reload-world': () => new Promise<null>((resolve) => (end = () => resolve(null))) },
  )
  await button('Reload World').dblClick()
  // Before the state says that something runs
  await expect.element(button('Quit Out')).toHaveAttribute('aria-disabled', 'true')
  end()
  await expect.element(button('Reload World')).not.toHaveAttribute('aria-disabled')
  expect(calls('game-link/reload-world')).toHaveLength(1)
})

test('quitting out is there where the tool wants it and the game can', async () => {
  const { page, button, change, calls } = await setup(
    WorldActions,
    { quitOut: true },
    {},
    {
      'game-link/quit-out': () => null,
    },
  )
  await button('Quit Out').click()
  await vi.waitFor(() => expect(calls('game-link/quit-out')).toHaveLength(1))
  change({ activity: 'QuittingOut' })
  await expect.element(page.getByText('Quitting out...')).toBeVisible()
  change({ activity: 'Sending' })
  await expect.element(page.getByText('Busy with another tool')).toBeVisible()
  change({ activity: null, lastQuitOut: 'The game did not respond' })
  await expect.element(page.getByText('The game did not respond')).toBeVisible()
  change({ offersQuitOut: false })
  await expect.element(button('Quit Out')).not.toBeInTheDocument()
  await expect.element(button('Reload World')).toBeVisible()
})

test('a game that is not saved first says so', async () => {
  const { page, button } = await setup(WorldActions, {}, { worldReloadSaves: false, offersQuitOut: false })
  await expect.element(page.getByText('Progress is lost')).toBeVisible()
  await button('Reload World').hover()
  await expect.element(page.getByRole('tooltip')).toHaveTextContent('Not saved first')
})

test('a refusal is shown, and the next try takes it away', async () => {
  let taken = true
  const { page, button } = await setup(
    WorldActions,
    {},
    {},
    {
      'game-link/reload-world': () => {
        if (taken) throw refused('Another tool was faster')
        return null
      },
    },
  )
  await button('Reload World').click()
  await expect.element(page.getByRole('alert')).toMatchTextContent('Another tool was faster')
  taken = false
  await button('Reload World').click()
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('without a way into the game the button says why', async () => {
  const message = 'Not on this system'
  const { page, button } = await setup(WorldActions, {}, { available: false, message })
  await expect.element(button('Reload World')).toHaveAttribute('aria-disabled', 'true')
  await button('Reload World').hover({ force: true })
  await expect.element(page.getByRole('tooltip')).toMatchTextContent(message)
})

test('a game without world actions shows none', async () => {
  const { page, calls } = await setup(
    WorldActions,
    { quitOut: true },
    { offersWorldReload: false, offersQuitOut: false },
  )
  await vi.waitFor(() => expect(calls('game-link/state')).not.toHaveLength(0))
  await expect.element(page.getByRole('button')).not.toBeInTheDocument()
})

/** The character reloader over three characters, kept as Rust does. */
async function characters(first: Partial<CharacterReloaderInfo> = {}, more: MockHandlers = {}) {
  const names = [
    ['c0000', 'Player'],
    ['c2120', 'Malenia'],
    ['c4710', 'Morgott'],
  ]
  const included = new Set<number>()
  let info = { supported: true, watches: false, version: 1, ...first }
  const rows = () =>
    names.map(([name, alias], id) => ({ id, cells: [name!, alias!, included.has(id) ? 'included' : ''] }))
  const lists = fakeLists({ 'game-link/characters': rows() })
  lists.doc = RELOADER
  let changed: (doc: number, version: number) => void = () => {}
  const edited = () => {
    info = { ...info, version: info.version + 100 }
    lists.rows['game-link/characters'] = rows()
    changed(RELOADER, info.version)
  }
  const setupResult = await setup(
    CharacterReloader,
    {},
    {},
    {
      ...lists.handlers,
      'game-link/character-reloader': () => ({ ...info, included: included.size, docs: [RELOADER] }),
      'game-link/include-characters': (args) => {
        for (const id of args.characters ?? names.keys()) {
          if (args.included) included.add(id)
          else included.delete(id)
        }
        edited()
        return null
      },
      'game-link/watch-characters': (watches) => {
        info = { ...info, watches }
        edited()
        return null
      },
      'game-link/reload-characters': () => null,
      ...more,
    },
  )
  changed = setupResult.changed
  const box = (name: string) => setupResult.page.getByRole('checkbox', { name, exact: true })
  return { ...setupResult, included, box }
}

test('characters are included one by one, and all or none whatever the filter', async () => {
  const { page, box, button, included, calls } = await characters()
  await expect.element(page.getByText('Malenia')).toBeVisible()
  await box('c2120').click()
  await expect.element(box('c2120')).toBeChecked()
  expect([...included]).toEqual([1])

  await page.getByRole('textbox').fill('c47')
  await expect.element(box('c2120')).not.toBeInTheDocument()
  await button('All').click()
  await vi.waitFor(() => expect(included.size).toBe(3))
  await expect.element(box('c4710')).toBeChecked()
  await button('None').click()
  await expect.element(box('c4710')).not.toBeChecked()
  expect(included.size).toBe(0)
  expect(calls('game-link/include-characters').map((call) => call.args)).toEqual([
    { characters: [1], included: true },
    { characters: null, included: true },
    { characters: null, included: false },
  ])
})

test('the filter of the list goes to Rust, with its exact switch', async () => {
  const { page, box, calls } = await characters()
  await page.getByRole('textbox').fill('c0000')
  await expect.element(box('c4710')).not.toBeInTheDocument()
  await page.getByRole('checkbox').first().click()
  await vi.waitFor(() => {
    const last = calls('list/refresh').at(-1)
    expect((last?.args as { args: unknown }).args).toEqual({ filter: 'c0000', exact: true })
  })
})

test('Space on a character includes it', async () => {
  const { box, included } = await characters()
  await expect.element(box('c0000')).toBeVisible()
  ;(box('c0000').element() as HTMLElement).focus()
  await userEvent.keyboard(' ')
  await vi.waitFor(() => expect([...included]).toEqual([0]))
})

test('reloading needs a character and a free link, and a failure is shown', async () => {
  let failure = 'The game is not running'
  const { page, button, box, change, calls } = await characters(
    {},
    {
      'game-link/reload-characters': () => {
        if (failure) throw refused(failure)
        return null
      },
    },
  )
  const reload = button('Reload Characters')
  await expect.element(reload).toHaveAttribute('aria-disabled', 'true')
  await reload.hover({ force: true })
  await expect.element(page.getByRole('tooltip')).toMatchTextContent('No characters are included.')

  await box('c0000').click()
  await expect.element(reload).not.toHaveAttribute('aria-disabled')
  await reload.click()
  await expect.element(page.getByRole('alert')).toMatchTextContent(failure)
  failure = ''
  await reload.click()
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()

  change({ activity: 'ReloadingWorld' })
  await expect.element(reload).toHaveAttribute('aria-disabled', 'true')
  await expect.element(page.getByRole('status')).toHaveTextContent('Busy with another tool')
  await reload.click({ force: true })
  // The file watcher does it
  change({ activity: 'ReloadingCharacters' })
  await expect.element(page.getByRole('status')).toHaveTextContent('Reloading characters...')
  await expect.element(reload).toHaveAttribute('aria-disabled', 'true')
  expect(calls('game-link/reload-characters')).toHaveLength(2)
})

test('a double click reloads the characters once', async () => {
  let end = () => {}
  const { page, button, box, calls } = await characters(
    {},
    { 'game-link/reload-characters': () => new Promise<null>((resolve) => (end = () => resolve(null))) },
  )
  await box('c0000').click()
  await expect.element(button('Reload Characters')).not.toHaveAttribute('aria-disabled')
  await button('Reload Characters').dblClick()
  await expect.element(page.getByRole('status')).toHaveTextContent('Reloading characters...')
  end()
  await expect.element(button('Reload Characters')).not.toHaveAttribute('aria-disabled')
  expect(calls('game-link/reload-characters')).toHaveLength(1)
})

test('without a way into the game characters cannot be reloaded, and the button says why', async () => {
  const message = 'Not on this system'
  const { page, button, box, change } = await characters()
  await box('c0000').click()
  await expect.element(button('Reload Characters')).not.toHaveAttribute('aria-disabled')
  change({ available: false, message })
  await expect.element(button('Reload Characters')).toHaveAttribute('aria-disabled', 'true')
  await button('Reload Characters').hover({ force: true })
  await expect.element(page.getByRole('tooltip')).toMatchTextContent(message)
})

test('the file watcher has its switch', async () => {
  const { box, calls } = await characters()
  await expect.element(box('Enable File Watcher')).not.toBeChecked()
  await box('Enable File Watcher').click()
  await expect.element(box('Enable File Watcher')).toBeChecked()
  await box('Enable File Watcher').click()
  await expect.element(box('Enable File Watcher')).not.toBeChecked()
  expect(calls('game-link/watch-characters').map((call) => call.args)).toEqual([true, false])
})

test('a list that cannot be read shows why, and can be asked for again', async () => {
  let isDamaged = true
  const { page, button } = await characters(
    {},
    {
      'game-link/character-reloader': () => {
        if (isDamaged) throw refused('The project has no model')
        return { supported: true, included: 0, watches: false, version: 1, docs: [RELOADER] }
      },
    },
  )
  await expect.element(page.getByRole('alert')).toMatchTextContent('The project has no model')
  await expect.element(button('Reload Characters')).not.toBeInTheDocument()
  isDamaged = false
  await button('EDITOR_Fault_Retry').click()
  await expect.element(button('Reload Characters')).toBeVisible()
})

test('a game without character reload says so', async () => {
  const { page, button } = await characters({ supported: false })
  await expect.element(page.getByText('Not for this game')).toBeVisible()
  await expect.element(button('Reload Characters')).not.toBeInTheDocument()
})
