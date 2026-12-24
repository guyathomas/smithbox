import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { FmgInfo, TextContainerInfo, TextEntry, TextEntryDetails } from '../../../bindings/ed-text/text_core'
import type { TextCreator, TextPanel } from '../../../bindings/ed-text/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import Panel from './Panel.test.svelte'
import './panels'
import { listOutdated, panelOutdated } from './shared.svelte'

setTexts({
  TEXT_DeleteConfirm_Message_Associated: 'Delete {0} and {1}?',
  TEXT_Contents_Add_Group_Entry: 'Add {0}',
  TEXT_Creator_Checkbox_Create_Slot: 'Create {0}',
  TEXT_Creator_Entries_ID_Collision: 'Taken: {0}',
  TEXT_Creator_Result: 'Made {0}',
  TEXT_Container_Open_Failed: '{0} is broken',
  TEXT_History_Undo_Header: 'Undo ({0})',
  TEXT_History_Redo_Header: 'Redo ({0})',
})

const none = { text: '', exact: false }
const item: TextContainerInfo = {
  container: 3,
  path: '/msg/engus/item.msgbnd.dcx',
  name: 'item',
  displayName: 'Item',
  language: 'English',
  languageName: 'English',
  folder: null,
  unused: false,
  read: true,
  problem: null,
  fmgCount: 2,
  unsaved: true,
  vanilla: 'Modified',
}
const weapons: FmgInfo = {
  fmg: 7,
  id: 11,
  name: 'WeaponName.fmg',
  displayName: 'Weapons',
  internalName: 'Title_Weapons',
  group: 'Title',
  part: 'Base',
  grouped: true,
  entryCount: 2,
  unsaved: false,
  vanilla: 'Unchanged',
}
const shown: TextPanel = {
  container: item,
  isLoose: false,
  compression: 'DCX_KRAK',
  file: weapons,
  active: 51,
  selected: 1,
  searches: { containers: none, files: none, entries: none },
  deleted: null,
  isCompared: true,
  docs: [7],
  version: 1,
}
const entry = (entry: number, text: string | null): TextEntry => ({ entry, id: 100, text, vanilla: 'Unchanged' })
const details: TextEntryDetails = {
  version: 1,
  docs: [7, 8, 9],
  container: 3,
  fmg: 7,
  entry: entry(51, 'Dagger'),
  vanillaText: 'Dagger',
  group: [
    { fmg: 7, meaning: 'Title', label: 'Title', entry: entry(51, 'Dagger') },
    { fmg: 8, meaning: 'Summary', label: 'Summary', entry: entry(61, null) },
    { fmg: 9, meaning: 'Description', label: 'Description', entry: null },
  ],
}
const creator: TextCreator = {
  entry: 51,
  id: 100,
  isNull: false,
  slots: [
    { label: 'Title', text: 'Dagger', hasTemplate: true },
    { label: 'Summary', text: '', hasTemplate: false },
  ],
  docs: [7, 8],
  version: 1,
}
const language = (name: string, isPrimary: boolean, rows: TextContainerInfo[]) => ({
  language: name,
  title: name,
  isPrimary,
  folders: [
    {
      folder: null,
      title: null,
      rows: rows.map((info) => ({ label: info.displayName, selected: info.container === 3, hint: null, info })),
    },
  ],
})

type Which = 'containers' | 'files' | 'entries' | 'contents' | 'creator' | 'history'
async function setup(
  which: Which,
  change: Partial<TextPanel> = {},
  more: MockHandlers = {},
  settings: Partial<Settings> = {},
) {
  const lists = fakeLists({
    'text/view-entries': [
      { id: 51, cells: ['100', 'Dagger'] },
      { id: 52, cells: ['200', 'Sword', 'Old sword'], vanilla: 'Modified' },
    ],
  })
  lists.selected.add(51)
  lists.active = 51
  const mock = mockBackend({
    ...lists.handlers,
    'text/view': () => ({ ...shown, ...change }),
    'text/view/containers': () => ({
      version: 1,
      primaryLanguage: 'English',
      languages: [
        language('English', true, [item, { ...item, container: 4, displayName: 'Menu', unsaved: false }]),
        language('French', false, [{ ...item, container: 5, displayName: 'Objet' }]),
      ],
    }),
    'text/view/files': () => ({
      version: 1,
      docs: [7, 8],
      sections: [
        { title: 'Base', hint: 'Use this one', rows: [{ label: 'Weapons', selected: true, info: weapons }] },
        { title: 'DLC', hint: null, rows: [{ label: 'More', selected: false, info: { ...weapons, fmg: 8 } }] },
      ],
    }),
    'text/view/status-version': () => 1,
    'text/view/search': () => null,
    'text/view/select-container': () => null,
    'text/view/select-file': () => null,
    'text/view/find': () => false,
    'text/view/reference': () => ({
      version: 1,
      source: 'Vanilla',
      unread: null,
      texts: [{ entry: 51, text: 'Knife' }],
    }),
    'text/entry': () => details,
    'text/entry/set-text': () => null,
    'text/entry/set-id': () => null,
    'text/entry/add': () => null,
    'text/languages': () => [{ language: 'French', category: 3, name: 'Français' }],
    'text/copied': () => 0,
    'text/sync/sources': () => [],
    'text/exports': () => [],
    'text/selection/associated': () => 4,
    'text/selection/duplicate': () => null,
    'text/selection/duplicate-by': () => ({ count: 2, skipped: 0 }),
    'text/selection/delete': () => null,
    'text/selection/edit': () => ({ changed: 1, selected: 1 }),
    'text/deleted/restore': () => 1,
    'text/creator': () => creator,
    'text/creator/templates': () => [
      { name: 'Reinforcement', isPrefix: false, amount: 1, spacing: 1, entries: ['', ' +1'] },
    ],
    'text/creator/create': () => ({ count: 3, taken: ['200'] }),
    'edit/undo-to': () => ({ docs: [], ids: 'All', reveal: null }),
    'settings/get': () => settings,
    'settings/set': () => null,
    ...more,
  })
  const page = await render(Panel, { which })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, row: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

test('what makes a list or a panel outdated', () => {
  const list = listOutdated(1, () => 0)
  const panel = panelOutdated(1, () => 0)
  const change = { kind: 'view-changed', project: 1, editor: 'text', view: 0 } as const
  expect(list({ ...change, change: 'Filter' }, [])).toBe('list')
  expect(list({ ...change, change: 'Selection' }, [])).toBe('rows')
  expect(list({ ...change, view: 1, change: 'Active' }, [])).toBeUndefined()
  expect(panel({ ...change, change: 'Selection' }, { docs: [7] })).toBe(true)
  expect(panel({ ...change, change: 'Closed' }, null)).toBe(false)
  expect(panel({ kind: 'files-changed', project: 1, unsaved: [] }, { docs: [7] })).toBe(true)
})

test('a language is unfolded and a container chosen', async () => {
  const { sent, page, row } = await setup('containers')
  await expect.element(row('Item\\*')).toHaveAttribute('aria-selected', 'true')
  expect(row('Objet').query()).toBeNull()
  await page.getByRole('button', { name: 'French' }).click()
  await row('Objet').click()
  await vi.waitFor(() => expect(sent('text/view/select-container')).toEqual([{ view: 0, container: 5 }]))
})

test('the arrow keys select the containers', async () => {
  const { sent, page } = await setup('containers')
  await page.getByRole('option', { name: /Item/ }).click()
  await userEvent.keyboard('{ArrowDown}')
  await vi.waitFor(() => expect(sent('text/view/select-container').at(-1)).toEqual({ view: 0, container: 4 }))
})

test('the menu of a container', async () => {
  const { mock, row } = await setup('containers', {}, { 'platform/write-clipboard': () => null })
  await row('Item').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Context_Path/ }).click()
  await vi.waitFor(() =>
    expect(mock.calls.find((call) => call.name === 'platform/write-clipboard')?.args).toBe(item.path),
  )
})

test('a container that is not read is read once, and why it cannot be', async () => {
  const unread = { ...item, read: false }
  const first = await setup(
    'files',
    { container: unread, file: null, docs: null },
    { 'text/view/open-container': () => new Promise(() => {}) },
  )
  await expect.element(first.page.getByText('TEXT_Container_Opening')).toBeVisible()
  await vi.waitFor(() => expect(first.sent('text/view/open-container')).toEqual([{ view: 0 }]))
  await first.page.unmount()
  const { page, sent } = await setup('files', { container: { ...unread, problem: 'Bad header' }, file: null })
  await expect.element(page.getByText('Item is broken')).toBeVisible()
  await expect.element(page.getByText('Bad header')).toBeVisible()
  expect(sent('text/view/open-container')).toEqual([])
})

test('choosing a file', async () => {
  const { sent, row } = await setup('files')
  await row('More').click()
  await vi.waitFor(() => expect(sent('text/view/select-file')).toEqual([{ view: 0, fmg: 8 }]))
})

test('the button for modified entries', async () => {
  const { sent, page } = await setup('entries')
  await page.getByRole('button', { name: 'TEXT_CogMenu_Filter_Modified' }).click()
  await vi.waitFor(() =>
    expect(sent('text/view/search')).toEqual([
      { view: 0, list: 'Entries', search: { text: 'modified', exact: false } },
    ]),
  )
})

test('one entry is deleted at once, more after a question', async () => {
  const one = await setup('entries')
  await one.row('Dagger').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Action_Delete/ }).click()
  await vi.waitFor(() => expect(one.sent('text/selection/delete')).toEqual([{ view: 0 }]))
  await one.page.unmount()

  const { sent, row } = await setup('entries', { selected: 2 })
  await row('Dagger').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Action_Delete/ }).click()
  await expect.element(screen.getByText(/Delete 2 and 4/)).toBeVisible()
  expect(sent('text/selection/delete')).toEqual([])
  await screen.getByRole('button', { name: 'TEXT_DeleteConfirm_Action_Delete' }).click()
  await vi.waitFor(() => expect(sent('text/selection/delete')).toEqual([{ view: 0 }]))
})

test('duplicating by an offset', async () => {
  const { sent, row } = await setup('entries')
  await row('Dagger').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /Duplicate_By/ }).click()
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByRole('button', { name: /Submit/ })).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('textbox').first().fill('100')
  await dialog.getByRole('textbox').nth(1).fill('2')
  await dialog.getByRole('button', { name: /Submit/ }).click()
  await vi.waitFor(() =>
    expect(sent('text/selection/duplicate-by')).toEqual([{ view: 0, offset: 100, amount: 2, adjusts: true }]),
  )
})

test('finding and replacing in the selected entries', async () => {
  const { sent, row } = await setup('entries')
  await row('Dagger').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /BulkEdit_Action/ }).click()
  const dialog = screen.getByRole('dialog')
  await dialog.getByRole('combobox').click()
  await screen.getByRole('option', { name: /Mode_Replace/ }).click()
  await dialog.getByRole('textbox', { name: /Label_Find/ }).fill('g')
  await dialog.getByRole('textbox', { name: /Label_Replace/ }).fill('k')
  await dialog.getByRole('checkbox').click()
  await dialog.getByRole('button', { name: 'TEXT_BulkEdit_Apply' }).click()
  await vi.waitFor(() =>
    expect(sent('text/selection/edit')).toEqual([
      { view: 0, with: { kind: 'Replace', find: 'g', with: 'k', ignore_case: true } },
    ]),
  )
})

test('finding an entry: from the top, then the next one', async () => {
  const { sent, page } = await setup('entries')
  await page.getByRole('button', { name: 'TEXT_Find_Title' }).click()
  const dialog = screen.getByRole('dialog')
  await dialog.getByRole('textbox').fill('200')
  // The click leaves the field, and is not for a second search
  await dialog.getByRole('button', { name: 'TEXT_Find_Next' }).click()
  await expect.element(dialog.getByText('TEXT_Find_Not_Found')).toBeVisible()
  expect(sent('text/view/find')).toEqual([{ view: 0, id: 200, text: null, from_selection: false }])
  await dialog.getByRole('button', { name: 'TEXT_Find_Next' }).click()
  await vi.waitFor(() =>
    expect(sent('text/view/find').at(-1)).toEqual({ view: 0, id: 200, text: null, from_selection: true }),
  )
  expect(sent('text/view/find')).toHaveLength(2)
})

test('entries that were deleted can only be restored', async () => {
  const { sent, page, row } = await setup('entries', { deleted: { count: 2, selected: 1 } })
  await row('Dagger').click({ button: 'right' })
  expect(screen.getByRole('menuitem').elements()).toHaveLength(2)
  await screen.getByRole('menuitem', { name: 'TEXT_Vanilla_Restore', exact: true }).click()
  await vi.waitFor(() => expect(sent('text/deleted/restore')).toEqual([{ view: 0, all: false }]))
  await page.getByRole('button', { name: /Restore_All/ }).click()
  await vi.waitFor(() => expect(sent('text/deleted/restore').at(-1)).toEqual({ view: 0, all: true }))
})

test('the texts of a group are edited', async () => {
  const { sent, page } = await setup('contents')
  await page.getByRole('textbox', { name: 'Title' }).fill('Knife')
  await page.getByRole('textbox', { name: 'Summary' }).click()
  await vi.waitFor(() =>
    expect(sent('text/entry/set-text')).toEqual([{ view: 0, changes: [{ entry: 51, text: 'Knife' }] }]),
  )
  // An entry without a text stays that way when nothing is typed
  await page.getByRole('textbox', { name: 'Title' }).click()
  expect(sent('text/entry/set-text')).toHaveLength(1)
  await page.getByRole('button', { name: 'Add Description' }).click()
  await vi.waitFor(() =>
    expect(sent('text/entry/add')).toEqual([{ view: 0, entries: [{ fmg: 9, id: 100, text: '' }] }]),
  )
})

test('an ID that is taken', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'It is taken', details: null })
  }
  const { page, sent } = await setup('contents', {}, { 'text/entry/set-id': refuse })
  const id = page.getByRole('textbox', { name: 'TEXT_Contents_Column_Header_ID' })
  await id.fill('200')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('It is taken')).toBeVisible()
  expect(sent('text/entry/set-id')).toEqual([{ view: 0, entry: 51, id: 200, grouped: null }])
  await id.fill('x')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('PROPS_Invalid_Number')).toBeVisible()
})

test('only the own text without groups, with the reference and the preview', async () => {
  const { page } = await setup(
    'contents',
    {},
    {},
    {
      TextEditor_Text_Entry_Enable_Grouped_Entries: false,
      TextEditor_Contents_Show_Reference: true,
      TextEditor_Contents_Show_Text_Preview: true,
    },
  )
  await expect.element(page.getByText('Knife')).toBeVisible()
  await expect.element(page.getByRole('note')).toBeVisible()
  const field = page.getByRole('textbox', { name: 'TEXT_Contents_Column_Header_Text' })
  await field.fill('<font color="#FF0000">Red')
  await expect.element(page.getByText('TEXT_Markup_Warning_Unclosed_Font')).toBeVisible()
  await expect.element(page.getByRole('note').getByText('Red')).toHaveStyle({ color: 'rgb(255, 0, 0)' })
  expect(page.getByRole('textbox', { name: 'Title' }).query()).toBeNull()
})

test('a series of entries', async () => {
  const { page, sent } = await setup('creator')
  await expect.element(page.getByRole('textbox').first()).toHaveValue('100')
  await page.getByRole('checkbox', { name: 'Create Summary' }).click()
  await page.getByRole('button', { name: 'TEXT_Creator_Apply_Template' }).click()
  await screen.getByRole('menuitem', { name: 'Reinforcement' }).click()
  await page.getByRole('button', { name: 'TEXT_Creator_Action_Create_Entries' }).click()
  await vi.waitFor(() =>
    expect(sent('text/creator/create')).toEqual([
      {
        view: 0,
        first: 100,
        amount: 1,
        spacing: 1,
        texts: ['Dagger', null],
        template: ['', ' +1'],
        is_prefix: false,
      },
    ]),
  )
  await expect.element(page.getByText('Made 3')).toBeVisible()
  await expect.element(page.getByText('Taken: 200')).toBeVisible()
})

test('undoing up to a step', async () => {
  const step = (id: number, name: string) => ({ id, name, details: null })
  const steps = { version: 1, refused: null, undo: [step(2, 'Second'), step(1, 'First')], redo: [step(3, 'Third')] }
  const { page, sent } = await setup('history', {}, { 'edit/steps': () => steps })
  await expect.element(page.getByText('Redo (1)')).toBeVisible()
  await page.getByRole('button', { name: 'First' }).click()
  await vi.waitFor(() => expect(sent('edit/undo-to')).toEqual([{ editor: 'text', view: 0, step: 1 }]))
})
