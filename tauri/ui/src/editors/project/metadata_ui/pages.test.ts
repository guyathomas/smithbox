import { afterEach, beforeEach, expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import type { MockHandlers } from '$lib/api/mock'
import { setTexts, startKit } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { startShell } from '$lib/shell'
import { texts as shared } from '$lib/shell/demo/assets'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { MetadataPage, Page } from '../../../bindings/ed-project/metadata_ui'
import type { StepInfo } from '../../../bindings/sb-edit/save_undo'
import type { Changes } from '../../../bindings/contract'
import type { EditorState } from '../../../bindings/sb-core/app_host'
import Aliases from './Aliases.svelte'
import Enums from './Enums.svelte'
import { forget } from './kept.svelte'

const files = import.meta.glob<{ Entries: { Key: string; Text: string }[] }>(
  [
    '../../../../../../src/Smithbox.Data/Assets/Localization/English/{Metadata*,Developer}.json',
    '../../../../../assets/Localization/English/core-metadata-ui.json',
  ],
  { eager: true, import: 'default' },
)
const texts = {
  ...shared,
  ...Object.fromEntries(Object.values(files).flatMap((file) => file.Entries.map(({ Key, Text }) => [Key, Text]))),
}

const metadata = (change: Partial<MetadataPage> = {}): MetadataPage => ({
  isLoaded: true,
  shown: { list: 7, name: 'Characters', count: 2, active: null, protected: null },
  isUnsaved: false,
  folder: '/mods/one/.smithbox/Assets/Aliases',
  docs: [7, 8],
  ...change,
})

let program: FakeProgram
let info: MetadataPage
let lists: ReturnType<typeof fakeLists>
let stops: (() => void)[] = []

interface Setup {
  /** null: no project is open. */
  states?: Record<string, EditorState> | null
  info?: Partial<MetadataPage>
  settings?: Record<string, unknown>
  more?: MockHandlers
}

const loaded: Record<string, EditorState> = { project: { kind: 'Loaded' }, param: { kind: 'Loaded' } }

async function start(page: Page, { states = loaded, info: change, settings, more }: Setup = {}) {
  info = metadata(change)
  lists = fakeLists({
    'project/entry-lists': [
      { id: 7, cells: ['Characters', '2', 'Unsaved'] },
      { id: 8, cells: ['Parts', '0', ''] },
    ],
    'project/entries':
      page === 'Aliases'
        ? [
            { id: 1, cells: ['c1000', 'Wolf', 'one, two'] },
            { id: 2, cells: ['c2000', 'Bear', ''] },
          ]
        : [
            { id: 1, cells: ['0', 'None', 'Nothing at all', ''] },
            { id: 2, cells: ['1', '', '', 'Japanese'] },
          ],
  })
  program = fakeProgram({
    ...lists.handlers,
    'settings/localization': () => ({ language: 'English', texts }),
    'project/metadata': () => info,
    'project/add-entry': () => null,
    'project/edit-entry': () => null,
    'project/sort-entries': () => null,
    'project/duplicate-entries': () => null,
    'project/delete-entries': () => null,
    'project/reload-aliases': () => null,
    'project/regenerate-aliases': () => null,
    'project/entries-text': () => 'c1000 Wolf',
    ...more,
  })
  Object.assign(program.settings, {
    Developer_Enable_Tools: false,
    Project_Alias_Editor_Use_Base_Source: true,
    Project_Alias_Editor_Use_Project_Source: true,
    Project_Alias_Export_Delimiter: ' ',
    ...settings,
  })
  if (states) {
    const { id } = program.addProject('one')
    program.editors[id] = states
  }
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(page === 'Aliases' ? Aliases : Enums)
  Object.assign((container as HTMLElement).style, { display: 'flex', width: '1200px', height: '700px' })
  stops.push(() => void unmount())
}

beforeEach(async () => {
  forget()
  await screen.viewport(1200, 700)
})
afterEach(async () => {
  // Of a test that failed
  if (dialog().elements().length) await userEvent.keyboard('{Escape}')
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
})

const calls = (name: string) => program.mock.calls.filter((call) => call.name === name).map(({ args }) => args)
const button = (name: string | RegExp) => screen.getByRole('button', { name, exact: true })
const field = (name: string) => screen.getByRole('textbox', { name, exact: true })
const dialog = () => screen.getByRole('dialog')
/** Chooses from a menu. One that is on or off is a `menuitemcheckbox`. */
async function menu(name: string, item: string | RegExp, role: 'menuitem' | 'menuitemcheckbox' = 'menuitem') {
  await screen.getByRole('menuitem', { name, exact: true }).click()
  await screen.getByRole(role, { name: item }).click()
}

test('without a project or its data there is a reason why', async () => {
  await start('Aliases', { states: null })
  await expect.element(screen.getByText("This project isn't loaded")).toBeVisible()
  expect(calls('project/metadata')).toEqual([])
})

test('while a project is opened the page says which', async () => {
  await start('Aliases', { states: null })
  await expect.element(screen.getByText("This project isn't loaded")).toBeVisible()
  const configuration = {
    guid: 'mine',
    name: 'My mod',
    projectPath: '',
    dataPath: '',
    folderTag: '',
    enableExternalMaterialData: false,
    editors: [],
  }
  const project = { configuration, game: 0, gameFolder: 'ER', autoLoad: false, open: null, state: null }
  program.mock.use({ 'project/list': () => ({ projects: [project], open: [], selected: null, loading: 'mine' }) })
  program.changed()
  await expect.element(screen.getByText(texts.PROJECT_Tab_Loading_Title!.replace('{0}', 'My mod'))).toBeVisible()
})

test('a project whose data could not be read says so', async () => {
  const error = { code: 'Io' as const, message: 'The disk is gone', details: null }
  await start('Aliases', { states: { project: { kind: 'Failed', error } } })
  await expect.element(screen.getByRole('alert').getByText('The disk is gone')).toBeVisible()
})

test('the enums need the params of the project', async () => {
  await start('Enums', { states: { project: { kind: 'Loaded' } } })
  await expect.element(button(texts.PROJECT_Tab_Enums_Enable_Params!)).toBeVisible()
  expect(calls('project/metadata')).toEqual([])
})

test('a field is applied when it is left, and says when that is refused', async () => {
  const refused = new ApiError({ code: 'Invalid', message: 'Not this name', details: null })
  let refuse = false
  await start('Aliases', {
    more: {
      'project/edit-entry': () => {
        if (refuse) throw refused
        return null
      },
    },
  })
  await field('Name: c1000').fill('Dog')
  expect(calls('project/edit-entry')).toEqual([])
  await userEvent.keyboard('{Tab}')
  await expect.poll(() => calls('project/edit-entry')).toEqual([{ list: 7, id: 1, field: 'Name', text: 'Dog' }])

  // Escape is for not doing it
  await field('Tags: c2000').fill('three')
  await userEvent.keyboard('{Escape}{Tab}')
  refuse = true
  await field('ID: c2000').fill('c3000')
  await userEvent.keyboard('{Tab}')
  await expect.element(screen.getByText('Not this name')).toBeVisible()
  expect(calls('project/edit-entry')).toHaveLength(2)
})

test('an option without a name in the language shows which one it has', async () => {
  await start('Enums')
  const name = field('Name: 1')
  await expect.element(name).toHaveValue('')
  await expect.element(name).toHaveAttribute('placeholder', 'No name for the current language (Japanese)')
  await expect.element(field('Description: 0')).toHaveValue('Nothing at all')
})

test('Enter in the list goes to the name of the row', async () => {
  await start('Aliases')
  await expect.element(field('Name: c2000')).toBeVisible()
  screen.getByRole('listbox', { name: 'Characters' }).element().focus()
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}')
  await expect.element(field('Name: c2000')).toHaveFocus()
})

test('adding shows all entries, and the row menu acts on what the search shows', async () => {
  await start('Aliases')
  const search = screen.getByRole('textbox', { name: texts.META_AliasMenu_Alias_Filter_Hint! })
  await search.fill('c2')
  await expect.element(field('Name: c1000')).not.toBeInTheDocument()
  await screen.getByRole('option', { name: /c2000/ }).click({ button: 'right', position: { x: 10, y: 8 } })
  await screen.getByRole('menuitem', { name: /^Delete/ }).click()
  await expect.poll(() => calls('project/delete-entries')).toEqual([{ list: 7, filter: 'c2' }])
  await button(texts.META_AliasMenu_Button_Add_Alias_TT!).click()
  await expect.element(search).toHaveValue('')
  expect(calls('project/add-entry')).toEqual([7])
})

test('an entry that no longer matches the search stays while the user types in it', async () => {
  await start('Aliases')
  const edited = (kind: 'Edit' | 'Undo') =>
    program.mock.emit({
      kind: 'doc-changed',
      project: 1,
      cause: { kind, history: { editor: 'project', view: 1 } },
      version: 50,
      docs: [lists.doc],
      ids: 'All',
    })
  await field('Name: c1000').fill('Fox')
  await userEvent.keyboard('{Tab}')
  await expect.element(field('Tags: c1000')).toHaveFocus()
  lists.rows['project/entries'] = lists.rows['project/entries']!.slice(1)
  edited('Edit')
  await new Promise((resolve) => setTimeout(resolve, 60))
  await userEvent.keyboard('boss')
  await expect.element(field('Tags: c1000')).toHaveValue('boss')
  await expect.element(field('Tags: c1000')).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  await expect
    .poll(() => calls('project/edit-entry'))
    .toEqual([
      { list: 7, id: 1, field: 'Name', text: 'Fox' },
      { list: 7, id: 1, field: 'Tags', text: 'boss' },
    ])
  await expect.element(field('Tags: c1000')).not.toBeInTheDocument()
  await expect.element(field('Tags: c2000')).toBeVisible()
})

test('going to another program is not leaving the field', async () => {
  await start('Aliases')
  await field('Name: c1000').fill('Fox')
  await userEvent.keyboard('{Tab}')
  lists.rows['project/entries'] = lists.rows['project/entries']!.slice(1)
  program.mock.emit({
    kind: 'doc-changed',
    project: 1,
    cause: { kind: 'Edit', history: { editor: 'project', view: 1 } },
    version: 50,
    docs: [lists.doc],
    ids: 'All',
  })
  await new Promise((resolve) => setTimeout(resolve, 60))
  // As the browser says it when the window loses the focus: the element keeps it
  const tags = field('Tags: c1000').element()
  tags.dispatchEvent(new FocusEvent('focusout', { bubbles: true, relatedTarget: null }))
  await new Promise((resolve) => setTimeout(resolve, 60))
  await expect.element(field('Tags: c1000')).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  await expect.element(field('Tags: c1000')).not.toBeInTheDocument()
})

test('entries that are only looked at have no fields', async () => {
  await start('Aliases')
  await expect.element(field('Name: c1000')).toBeVisible()
  await button(texts.META_AliasMenu_Alias_Read_Only_Active!).click()
  await expect.element(field('Name: c1000')).not.toBeInTheDocument()
  await expect.element(screen.getByText('Wolf', { exact: true })).toBeVisible()
  await expect.element(button(texts.META_AliasMenu_Button_Add_Alias_TT!)).toHaveAttribute('aria-disabled', 'true')
  // Also when another project was shown meanwhile
  program.selected = null
  program.changed()
  await expect.element(screen.getByText("This project isn't loaded")).toBeVisible()
  program.selected = program.open[0]!.id
  program.changed()
  await expect.element(screen.getByText('Wolf', { exact: true })).toBeVisible()
  await expect.element(field('Name: c1000')).not.toBeInTheDocument()
})

test('a file that can not be read keeps its entries as they are', async () => {
  const shown = { list: 7, name: 'Characters', count: 2, active: null, protected: 'Characters.json is broken' }
  await start('Aliases', { info: { shown } })
  await expect.element(screen.getByRole('alert').getByText('Characters.json is broken')).toBeVisible()
  await expect.element(screen.getByText('Wolf', { exact: true })).toBeVisible()
  await expect.element(field('Name: c1000')).not.toBeInTheDocument()
})

test('a source is only changed when unsaved aliases may be lost', async () => {
  await start('Aliases', { info: { isUnsaved: true } })
  await expect.element(screen.getByText('Sources: Base, Project')).toBeVisible()
  await menu('Data Source', texts.META_AliasMenu_Menu_Base_Source!, 'menuitemcheckbox')
  await dialog().getByRole('button', { name: 'Cancel', exact: true }).click()
  await expect.element(dialog()).not.toBeInTheDocument()
  expect(program.settings.Project_Alias_Editor_Use_Base_Source).toBe(true)

  await menu('Data Source', texts.META_AliasMenu_Menu_Base_Source!, 'menuitemcheckbox')
  await dialog().getByRole('button', { name: 'OK', exact: true }).click()
  await expect.poll(() => calls('project/reload-aliases')).toEqual([{ discard: true }])
  expect(program.settings.Project_Alias_Editor_Use_Base_Source).toBe(false)
  await expect.element(screen.getByText('Sources: Project')).toBeVisible()

  // With nothing to lose there is no question
  info = metadata()
  program.setUnsaved(1, [])
  await expect.poll(() => calls('project/metadata').length).toBeGreaterThan(1)
  await menu('Data Source', texts.META_AliasMenu_Menu_Project_Source!, 'menuitemcheckbox')
  await expect.poll(() => calls('project/reload-aliases')).toEqual([{ discard: true }, { discard: false }])
  await expect.element(screen.getByText('Sources: None')).toBeVisible()
})

test('the aliases of the project are only made anew after a question', async () => {
  await start('Aliases')
  const name = texts.META_AliasMenu_Menu_Regenerate_Project_Source!
  await menu('Options', new RegExp(name))
  await expect
    .element(dialog().getByText(texts.META_AliasMenu_Dialog_Delete_Current_Alias!, { exact: false }))
    .toBeVisible()
  expect(calls('project/regenerate-aliases')).toEqual([])
  await dialog().getByRole('button', { name, exact: true }).click()
  await expect.poll(() => calls('project/regenerate-aliases')).toEqual([{ discard: true }])
})

test('the delimiter is applied with Apply only', async () => {
  await start('Aliases')
  const name = texts.META_AliasMenu_Header_Export_Delimiter!
  await menu('Options', new RegExp(name))
  await dialog().getByRole('textbox').fill(' = ')
  await userEvent.keyboard('{Tab}')
  expect(program.settings.Project_Alias_Export_Delimiter).toBe(' ')
  await dialog().getByRole('button', { name: 'Apply', exact: true }).click()
  await expect.poll(() => program.settings.Project_Alias_Export_Delimiter).toBe(' = ')
  await expect.element(dialog()).not.toBeInTheDocument()
})

test('a type can be copied as text', async () => {
  await start('Aliases')
  await screen.getByRole('option', { name: /Parts/ }).click({ button: 'right' })
  await expect
    .element(screen.getByRole('menuitem', { name: texts.META_AliasMenu_Action_Copy_Entries_As_Text! }))
    .toBeVisible()
  // The table is for developers
  expect(screen.getByRole('menuitem').elements()).toHaveLength(5)
  await screen.getByRole('menuitem', { name: texts.META_AliasMenu_Action_Copy_Entries_As_Text! }).click()
  await expect.poll(() => calls('platform/write-clipboard')).toEqual(['c1000 Wolf'])
  expect(calls('project/entries-text')).toEqual([{ list: 8, table: false }])
})

test('what could not be saved is shown until it is', async () => {
  const error = { code: 'Io' as const, message: 'Another program has the file open.', details: null }
  await start('Aliases', {
    info: { isUnsaved: true },
    more: { 'files/save': () => ({ saved: [], failed: [{ name: 'Characters', error }], warnings: [] }) },
  })
  await expect.element(field('Name: c1000')).toBeVisible()
  await menu('File', new RegExp(texts.META_AliasMenu_Menu_Save_Local_Aliases!))
  await expect.element(screen.getByRole('alert').getByText('Another program has the file open.')).toBeVisible()
  expect(calls('files/save')).toEqual([{ editor: 'project', scope: { kind: 'Current', view: 1 } }])
  // As by Save All
  info = metadata()
  program.setUnsaved(1, [])
  await expect.element(screen.getByRole('alert')).not.toBeInTheDocument()
  // Nor with the next edit
  info = metadata({ isUnsaved: true })
  program.setUnsaved(1, [{ editor: 'project', name: 'Characters', doc: 7 }])
  await new Promise((resolve) => setTimeout(resolve, 60))
  await expect.element(screen.getByRole('alert')).not.toBeInTheDocument()
})

test('a save that fails with nothing unsaved says so at once', async () => {
  const error = { code: 'Io' as const, message: 'Another program has the file open.', details: null }
  let failed = [{ name: 'Characters', error }]
  await start('Aliases', { more: { 'files/save': () => ({ saved: [], failed, warnings: [] }) } })
  await expect.element(field('Name: c1000')).toBeVisible()
  const save = () => menu('File', new RegExp(texts.META_AliasMenu_Menu_Save_Local_Aliases!))
  await save()
  await expect.element(screen.getByRole('alert').getByText('Another program has the file open.')).toBeVisible()
  failed = []
  await save()
  await expect.element(screen.getByRole('alert')).not.toBeInTheDocument()
})

test('a developer picks the source of Smithbox once, and again when it was another folder', async () => {
  const folders = ['/wrong', '/smithbox']
  await start('Enums', {
    settings: { Developer_Enable_Tools: true },
    more: {
      'platform/pick-folder': () => folders.shift() ?? null,
      'project/save-base': ({ folder }) => {
        if (folder === '/wrong') throw new ApiError({ code: 'Invalid', message: 'Not the source', details: null })
        return { saved: ['WORDS'], failed: [], warnings: [] }
      },
    },
  })
  await expect.element(field('Name: 0')).toBeVisible()
  const save = async (count: number) => {
    await menu('File', texts.META_EnumMenu_Menu_Save_Base_Enums!)
    await expect.poll(() => calls('project/save-base')).toHaveLength(count)
  }
  await save(1)
  await save(2)
  await save(3)
  expect(calls('platform/pick-folder')).toHaveLength(2)
  expect(calls('project/save-base').at(-1)).toEqual({ page: 'Enums', folder: '/smithbox' })
})

test('undo names its step, and Undo All goes to the first', async () => {
  const step = (id: number, name: string): StepInfo => ({ id, name, details: null })
  const steps = { version: 1, refused: null, undo: [step(5, 'Sort: Parts'), step(3, 'Edit: Parts')], redo: [] }
  await start('Aliases', { more: { 'edit/steps': () => steps, 'edit/undo-to': () => ({}) as Changes } })
  await expect.element(field('Name: c1000')).toBeVisible()
  await screen.getByRole('menuitem', { name: 'Edit', exact: true }).click()
  await expect.element(screen.getByRole('menuitem', { name: /^Undo: Sort: Parts/ })).toBeVisible()
  await screen.getByRole('menuitem', { name: 'Undo All' }).click()
  await expect.poll(() => calls('edit/undo-to')).toEqual([{ editor: 'project', view: 1, step: 3 }])
})
