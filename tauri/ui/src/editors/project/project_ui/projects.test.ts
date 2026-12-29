import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { setTexts, startKit } from '$lib/kit'
import { texts as shared } from '$lib/shell/demo/assets'
import { shell, startShell } from '$lib/shell'
import { answerPrompt, closeProject, prompt } from '$lib/shell/unsaved.svelte'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { FormCheck, FoundBackups, NewProject } from '../../../bindings/ed-project/project_ui'
import type { ListedProject, ProjectConfiguration } from '../../../bindings/sb-core/app_host'
import own from '../../../../../assets/Localization/English/core-project-ui.json'
import { cleanPath, editor } from './store.svelte'
import Projects from './Projects.svelte'
import { groupProjects } from './sidebar'

const texts: Record<string, string> = {
  ...shared,
  ...Object.fromEntries(own.Entries.map(({ Key, Text }) => [Key, Text])),
}

const project = (name: string, more: Partial<ProjectConfiguration> = {}, rest: Partial<ListedProject> = {}) => ({
  configuration: {
    guid: `guid-${name}`,
    name,
    projectPath: `/mods/${name}`,
    dataPath: '/game',
    folderTag: '',
    enableExternalMaterialData: false,
    editors: ['param'],
    ...more,
  },
  game: 8,
  gameFolder: 'ER',
  autoLoad: false,
  open: null,
  state: null,
  ...rest,
})

let program: FakeProgram
let list: ListedProject[]
/** Folders that aren't there. */
let gone: Set<string>
let created: NewProject[]
let stops: (() => void)[] = []

async function start(projects: ListedProject[] = []) {
  list = projects
  gone = new Set()
  created = []
  program = fakeProgram({
    'settings/localization': () => ({ language: 'English', texts }),
    'project/list': () => ({
      projects: list.map((one) => {
        const open = program.open.find(({ guid }) => guid === one.configuration.guid)
        return { ...one, open: open?.id ?? null, state: open?.state ?? null }
      }),
      open: program.open,
      selected: program.selected,
      loading: null,
    }),
    'project/games': () => ({
      games: [
        { game: 8, folder: 'ER', installed: '/steam/er', editors: ['param', 'map'] },
        { game: 5, folder: 'DS3', installed: '/steam/ds3', editors: ['param'] },
        { game: 1, folder: 'DES', installed: null, editors: ['param'] },
      ],
      written: ['param'],
    }),
    'project/check': ({ game, name, projectPath, dataPath }): FormCheck => ({
      problems: [
        ...(game
          ? []
          : [{ field: 'Game' as const, isWarning: false, key: 'PROJECT_Field_Type_Missing', arguments: [] }]),
        ...(dataPath && !gone.has(dataPath)
          ? []
          : [
              { field: 'DataPath' as const, isWarning: false, key: 'PROJECT_Field_Data_Path_Not_Found', arguments: [] },
            ]),
      ],
      name,
      hasProjectFolder: !!projectPath && !gone.has(projectPath),
      hasDataFolder: !!dataPath && !gone.has(dataPath),
      newFolder: null,
    }),
    'project/create': (form) => {
      created.push(form)
      list = [...list, project(form.name, { dataPath: form.dataPath, projectPath: form.projectPath })]
      return `guid-${form.name}`
    },
    'project/open': ({ guid }) => {
      const { name } = list.find((one) => one.configuration.guid === guid)!.configuration
      if (gone.has('/game')) throw new ApiError({ code: 'Invalid', message: 'No game folder', details: null })
      const { id } = program.addProject(name)
      program.changed()
      return id
    },
    'project/save-descriptor': (saved) => {
      list = list.map((one) => (one.configuration.guid === saved.guid ? { ...one, configuration: saved } : one))
      return null
    },
    'project/me3': () => ({ isSupported: true, profile: null, hasFolder: false }),
    'project/search': () => [],
  })
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Projects)
  Object.assign((container as HTMLElement).style, { display: 'flex', width: '1200px', height: '700px' })
  stops.push(() => void unmount())
}

beforeEach(async () => {
  await page.viewport(1200, 700)
})
afterEach(async () => {
  answerPrompt('cancel')
  await vi.waitFor(() => expect(prompt.action).toBeUndefined())
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
  editor.cancelCreate()
  editor.selected = undefined
  editor.drafts.clear()
  editor.failures.clear()
})

const button = (name: string) => page.getByRole('button', { name, exact: true })
const row = (name: string) => page.getByText(name, { exact: true }).first()
const calls = (name: string) => program.mock.calls.filter((call) => call.name === name)
const nameField = () => page.getByRole('textbox', { name: 'Project Name' })

test('the list has a group for each game, tags first', () => {
  const groups = groupProjects(
    [
      project('b'),
      project('C', { folderTag: 'z' }),
      project('A'),
      project('old', {}, { gameFolder: 'DS3' }),
      project('lost', {}, { gameFolder: 'NONE', game: 0 }),
      project('d', { folderTag: 'Y' }),
    ],
    ['DES', 'DS3', 'ER'],
  )
  expect(groups.map(({ key, count }) => [key, count])).toEqual([
    ['game_DS3', 1],
    ['game_ER', 4],
    ['game_Undefined', 1],
  ])
  const names = groups[1]!.tags.map(({ tag, projects }) => [tag, ...projects.map((one) => one.configuration.name)])
  expect(names).toEqual([
    ['Y', 'd'],
    ['z', 'C'],
    ['', 'A', 'b'],
  ])
})

test('the list doesn’t wait for the games', () => {
  const groups = groupProjects([project('a'), project('b', {}, { gameFolder: 'NONE' })], [])
  expect(groups.map(({ key }) => key)).toEqual(['game_ER', 'game_Undefined'])
})

test('a path from Explorer loses its quotation marks', () => {
  expect(cleanPath(' "C:\\My Mods\\A" ')).toBe('C:\\My Mods\\A')
  expect(cleanPath('/a "b"')).toBe('/a "b"')
})

test('without projects it shows how to begin, and a game fills in its folder', async () => {
  await start()
  await expect.element(button('New Project').first()).toBeVisible()
  await page.getByRole('button', { name: /Elden Ring/ }).click()
  const data = page.getByRole('textbox', { name: /Game/ }).first()
  await expect.element(data).toHaveValue('/steam/er')

  // Another game brings its own folder, but not over one the user has typed
  editor.chooseGame(editor.game('DS3'))
  await expect.element(data).toHaveValue('/steam/ds3')
  await data.fill('"/my game"')
  await userEvent.tab()
  editor.chooseGame(editor.game('ER'))
  expect(editor.form).toMatchObject({ game: 8, dataPath: '/my game' })

  await nameField().fill('Mine')
  await userEvent.tab()
  await page
    .getByRole('button', { name: /^Create/ })
    .last()
    .click()
  await expect.poll(() => shell.project?.name).toBe('Mine')
  expect(created).toHaveLength(1)
  expect(created[0]).toMatchObject({ game: 8, name: 'Mine', dataPath: '/my game' })
  expect(editor.creating).toBe(false)
})

test('a missing game folder leads to a new one', async () => {
  await start([project('Lost')])
  gone.add('/game')
  await row('Lost').click()
  await expect.element(page.getByText(/data folder isn't there/)).toBeVisible()
  await button('Load').click()
  await expect.element(page.getByText('No game folder')).toBeVisible()

  await button('Use Steam Install').first().click()
  await expect.element(page.getByText(/data folder isn't there/)).not.toBeInTheDocument()
  await button('Update Project').click()
  await expect.poll(() => list[0]!.configuration.dataPath).toBe('/steam/er')
  await expect.poll(() => editor.drafts.size).toBe(0)
})

test('settings stay unapplied until Update, also while another project is looked at', async () => {
  await start([project('One'), project('Two')])
  await row('One').click()
  await nameField().fill('Renamed')
  await row('Two').click()
  await expect.element(nameField()).toHaveValue('Two')
  await expect.element(button('Update Project')).not.toBeInTheDocument()
  await row('One').click()
  await expect.element(nameField()).toHaveValue('Renamed')
  expect(calls('project/save-descriptor')).toHaveLength(0)

  await button('Revert').click()
  await expect.element(nameField()).toHaveValue('One')
  await nameField().fill('Again')
  await userEvent.keyboard('{Escape}')
  expect(editor.drafts.size).toBe(0)
})

test('an open project is loaded again with its new settings, after the question', async () => {
  await start([project('One')])
  const one = program.addProject('One')
  program.changed()
  const reloads: string[] = []
  program.mock.use({
    'project/reload': () => {
      reloads.push(list[0]!.configuration.name)
      return one.id
    },
  })
  await expect.element(nameField()).toHaveValue('One')
  program.setUnsaved(one.id, [{ name: 'NpcParam', editor: 'param' } as never])
  await nameField().fill('Renamed')
  await userEvent.tab()
  await button('Update Project').click()
  await expect.poll(() => prompt.state === 'asking' && prompt.action).toBe('Reload')
  answerPrompt('cancel')
  await vi.waitFor(() => expect(prompt.action).toBeUndefined())
  expect(list[0]!.configuration.name).toBe('One')
  expect(editor.drafts.size).toBe(1)

  await button('Update Project').click()
  await expect.poll(() => prompt.state === 'asking' && prompt.action).toBe('Reload')
  answerPrompt('discard')
  await expect.poll(() => reloads).toEqual(['Renamed'])
  await expect.poll(() => editor.drafts.size).toBe(0)
})

test('closing asks about settings that aren’t applied, and discards them', async () => {
  await start([project('One')])
  const one = program.addProject('One')
  program.changed()
  await expect.element(nameField()).toHaveValue('One')
  await nameField().fill('Renamed')
  const closed = closeProject(one)
  await expect.poll(() => prompt.state === 'asking' && prompt.action).toBe('Unload')
  expect(prompt.groups).toHaveLength(1)
  answerPrompt('discard')
  expect(await closed).toBe(true)
  expect(editor.drafts.size).toBe(0)
  expect(list[0]!.configuration.name).toBe('One')
})

test('an editor that failed says so on the project', async () => {
  await start([project('One')])
  const one = program.addProject('One')
  program.editors[one.id] = {
    param: { kind: 'Failed', error: { code: 'Io', message: 'regulation.bin is missing', details: null } },
  }
  program.changed()
  await expect.element(page.getByText('regulation.bin is missing')).toBeVisible()
  await expect.element(button('Retry')).toBeVisible()
})

const backups: FoundBackups = {
  id: 7,
  count: 2,
  bakCount: 1,
  size: '3 KB',
  names: ['a.bak', 'b.prev'],
  last: 'b.prev',
  keptOriginals: false,
}

test('backups are deleted only when the user agrees', async () => {
  await start([project('One')])
  const deleted: number[] = []
  program.mock.use({
    'project/find-backups': () => backups,
    'project/delete-backups': (id) => {
      deleted.push(id)
      return []
    },
  })
  await row('One').click()
  await page.getByRole('button', { name: 'Maintenance' }).click()
  await button('Delete Backup Files').click()
  await expect.element(page.getByText(/a\.bak/)).toBeVisible()
  await expect.element(page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).last()).toHaveFocus()
  await button('Cancel').last().click()
  await expect.element(page.getByText(/a\.bak/)).not.toBeInTheDocument()
  expect(deleted).toEqual([])
  await button('Delete Backup Files').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete Backup Files' }).click()
  await expect.element(page.getByText('2 deleted.')).toBeVisible()
  expect(deleted).toEqual([7])
})

test('cancelling a backup search ignores a successful result that beats cancellation', async () => {
  await start([project('One')])
  let complete!: () => void
  const pending = new Promise<void>((resolve) => (complete = resolve))
  program.mock.use({
    'project/find-backups': async ({ kind }, { progress }) => {
      if (kind === 'Files') return backups
      progress(0.25, 'Inspecting the first save')
      await pending
      return { ...backups, id: 8, names: ['oldest', 'newest'], last: 'newest' }
    },
    // The backend completed before it saw the request to stop.
    'task/cancel': () => {
      complete()
      return null
    },
  })
  await row('One').click()
  await button('Maintenance').click()
  await button('Delete Timestamped Backups').click()
  await expect.element(page.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '25')
  await expect.element(page.getByText('Inspecting the first save')).toBeVisible()
  await button('Cancel').last().click()
  await expect.poll(() => calls('task/cancel')).toHaveLength(1)
  await expect.element(page.getByRole('progressbar')).not.toBeInTheDocument()
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  await button('Delete Backup Files').click()
  await expect.element(page.getByText(/a\.bak/)).toBeVisible()
  await expect.element(page.getByText(/oldest/)).not.toBeInTheDocument()
  await button('Cancel').last().click()
  expect(calls('project/delete-backups')).toEqual([])
})

test('switching project stops an unfinished search and closes an existing backup question', async () => {
  await start([project('One'), project('Two')])
  let complete!: () => void
  const pending = new Promise<void>((resolve) => (complete = resolve))
  program.mock.use({
    'project/find-backups': async ({ guid }) => {
      if (guid === 'guid-One') await pending
      return backups
    },
    'task/cancel': () => {
      complete()
      return null
    },
  })
  await row('One').click()
  await button('Maintenance').click()
  await button('Delete Backup Files').click()
  await expect.element(page.getByRole('progressbar')).toBeVisible()
  await row('Two').click()
  await expect.poll(() => calls('task/cancel')).toHaveLength(1)
  await expect.element(nameField()).toHaveValue('Two')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  await button('Maintenance').click()
  await button('Delete Backup Files').click()
  await expect.element(page.getByText(/a\.bak/)).toBeVisible()
  // Simulate a selection change from the shell while the page is modal.
  editor.select('guid-One')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  await expect.element(nameField()).toHaveValue('One')
  expect(calls('project/delete-backups')).toEqual([])
})

test('saving new folders for the same project cancels a search and dismisses a stale review', async () => {
  await start([project('One')])
  let complete!: () => void
  const pending = new Promise<void>((resolve) => (complete = resolve))
  program.mock.use({
    'project/find-backups': async ({ kind }) => {
      if (kind === 'Folders') await pending
      return backups
    },
    'task/cancel': () => {
      complete()
      return null
    },
  })
  await row('One').click()
  await button('Maintenance').click()
  await button('Delete Timestamped Backups').click()
  await expect.element(page.getByRole('progressbar')).toBeVisible()
  editor.edit('guid-One', { projectPath: '/mods/new' })
  await button('Update Project').click()
  await expect.poll(() => calls('task/cancel')).toHaveLength(1)
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  await button('Maintenance').click()
  await button('Delete Backup Files').click()
  await expect.element(page.getByText(/a\.bak/)).toBeVisible()
  editor.edit('guid-One', { dataPath: '/mods/new' })
  await editor.update('guid-One')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  expect(calls('project/delete-backups')).toEqual([])
})

test('changing projects after approval never cancels a deletion in progress', async () => {
  await start([project('One'), project('Two')])
  let finish!: () => void
  const pending = new Promise<void>((resolve) => (finish = resolve))
  program.mock.use({
    'project/find-backups': () => backups,
    'project/delete-backups': async () => {
      await pending
      return []
    },
    'task/cancel': () => null,
  })
  await row('One').click()
  await button('Maintenance').click()
  await button('Delete Backup Files').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete Backup Files' }).click()
  try {
    await expect.poll(() => calls('project/delete-backups').map((call) => call.args)).toEqual([7])
    await expect.element(page.getByRole('progressbar')).not.toBeInTheDocument()
    await row('Two').click()
    await expect.element(nameField()).toHaveValue('Two')
    expect(calls('task/cancel')).toEqual([])
  } finally {
    finish()
  }
})

test('a button that moves while it is pressed is still clicked', async () => {
  await start([project('One')])
  await row('One').click()
  await page.getByRole('button', { name: 'Maintenance' }).click()
  await nameField().fill('Renamed')
  // Leaving the field puts the notice above everything
  await button('Open Project Directory').click()
  await expect.poll(() => calls('platform/open-folder')).toHaveLength(1)
  expect(editor.drafts.size).toBe(1)
})
