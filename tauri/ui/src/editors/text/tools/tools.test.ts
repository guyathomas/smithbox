import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts, type MenuAction, type MenuItem } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  StoredTexts,
  TextImportPlan,
  TextReplacementState,
  TextSearchQuery,
  TextSearchState,
} from '../../../bindings/ed-text/tools'
import type { TextPanel } from '../../../bindings/ed-text/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { exportTexts, importTexts } from './actions'
import { syncMenu, toolsMenu, transferMenu } from './menus'
import Tool from './Tool.test.svelte'

setTexts({
  TEXT_Search_Found: 'Found {0} of {1}',
  TEXT_TextReplacement_Preview_Selected_Count: '{0} of {1}',
  TEXT_TextReplacement_Applied: 'Changed {0}',
  TEXT_Coverage_Language_Row: '{0}: {1} missing, {2} same',
  TEXT_Coverage_File_Row: '{0}/{1}: {2}, {3}',
  TEXT_ImportPreview_Summary: '{0} new, {1} other, {2} kept, {3} same',
  TEXT_ImportPreview_Row_Changed: '~ {0}',
  TEXT_ImportPreview_More_Rows: 'and {0} more',
  TEXT_ImportPreview_Container_Mismatch: 'From {0}, not {1}',
})

const panel = {
  container: { container: 3, name: 'item', language: 'English', languageName: 'English', read: true, problem: null },
  file: { fmg: 7, name: 'WeaponName.fmg' },
  selected: 1,
  active: 51,
  deleted: null,
  docs: [7],
} as unknown as TextPanel

const stored = (name: string, more: Partial<StoredTexts> = {}): StoredTexts => ({
  path: `/mods/${name}.json`,
  name,
  container: 'item',
  language: 'English',
  files: 2,
  entries: 9,
  date: '2026-12-24 18:00',
  folder: '/mods',
  inProject: true,
  ...more,
})

const plan: TextImportPlan = {
  id: 77,
  name: 'mine',
  target: 'item',
  scope: 0,
  mode: 1,
  otherSource: 'menu',
  added: 0,
  changed: 300,
  kept: 0,
  identical: 4,
  files: [
    {
      label: 'WeaponName.fmg [11]',
      added: 0,
      changed: 300,
      kept: 0,
      identical: 4,
      rows: [{ kind: 'Changed', id: 2, old: 'Knife', new: 'Blade\nof fire' }],
    },
  ],
  unmatched: ['Other.fmg [99]'],
}

/** Each test has a project of its own, as what is written in the forms stays. */
let project = 100
function backend(more: MockHandlers = {}, settings: Partial<Settings> = {}) {
  project++
  const lists = fakeLists({
    'text/search': [{ id: 51, cells: ['Item - Weapons - 100', 'Dagger'] }],
    'text/replace': [
      { id: 51, cells: ['Item - Weapons - 100', 'Dagger', 'Dagger', 'Knife', '1'] },
      { id: 52, cells: ['Item - Weapons - 200', 'Sword', 'Sword', 'Knife', ''] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'text/view': () => panel,
    'text/languages': () => [
      { language: 'English', category: 2, name: 'English' },
      { language: 'French', category: 3, name: 'Français' },
      { language: 'German', category: 4, name: 'Deutsch' },
    ],
    'text/primary-language': () => 2,
    'text/exports': () => [],
    'settings/get': () => settings,
    'settings/set': () => null,
    ...more,
  })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, sent, api: projectApi(project) }
}
async function setup(
  which: 'search' | 'replace' | 'sync' | 'transfer' | 'coverage',
  more: MockHandlers = {},
  settings: Partial<Settings> = {},
) {
  const { mock, sent } = backend(more, settings)
  return { mock, sent, page: await render(Tool, { which, project }) }
}

const labels = (items: MenuItem[]) => items.flatMap((item) => (item !== '-' && 'label' in item ? item.label : []))
/** An entry of a menu by its way there. */
function find(items: MenuItem[], ...path: string[]): MenuAction {
  const [first, ...rest] = path
  const found = items.find((item) => item !== '-' && 'label' in item && item.label === first)
  if (!found || found === '-' || !('label' in found)) throw new Error(`${first} isn't in ${labels(items)}`)
  return rest.length ? find(found.items ?? [], ...rest) : found
}

test('searching for a text', async () => {
  const query: TextSearchQuery = { term: 'dagger', within: 'PrimaryLanguage', by: 'All', ignoreCase: true }
  let state: TextSearchState | null = null
  const { page, sent } = await setup('search', {
    'text/search/state': () => state,
    'text/search/run': () => (state = { run: 5, query, found: 1 }),
    'text/search/clear': () => (state = null),
    'text/search/copy': () => 1,
  })
  await page.getByRole('button', { name: 'TEXT_TextSearch_Action_Search' }).click()
  await expect.element(page.getByText('TEXT_TextSearch_No_Search_Term')).toBeVisible()
  await page.getByRole('textbox').fill('dagger')
  // The click leaves the field
  await page.getByRole('button', { name: 'TEXT_TextSearch_Action_Search' }).click()
  await vi.waitFor(() => expect(sent('text/search/run')).toEqual([{ view: 0, query }]))
  await expect.element(page.getByText('Found 1 of dagger')).toBeVisible()
  await expect.element(page.getByText('Item - Weapons - 100: Dagger')).toBeVisible()
  await page.getByRole('button', { name: 'TEXT_TextSearch_Action_Copy_Results' }).click()
  await vi.waitFor(() => expect(sent('text/search/copy')).toHaveLength(1))
  await page.getByRole('button', { name: 'TEXT_TextSearch_Action_Clear_Result' }).click()
  await vi.waitFor(() => expect(page.getByText('Found 1 of dagger').query()).toBeNull())
})

test('choosing what to replace', async () => {
  let state: TextReplacementState | null = null
  const { page, sent } = await setup('replace', {
    'text/replace/state': () => state,
    'text/replace/preview': (args) => {
      const { replacement } = args as { replacement: TextReplacementState['replacement'] }
      return (state = { run: 6, replacement, found: 2, included: 1 })
    },
    'text/replace/include': () => (state = { ...state!, included: 2 }),
    'text/replace/apply': () => {
      state = null
      return 2
    },
  })
  const apply = page.getByRole('button', { name: 'TEXT_TextReplacement_Apply_Replacement' })
  await expect.element(apply).toBeDisabled()
  const fields = page.getByRole('textbox')
  await fields.first().fill('Dagger|Sword')
  await fields.last().fill('Knife')
  await page.getByRole('button', { name: 'TEXT_TextReplacement_Action_Preview_Edit' }).click()
  await vi.waitFor(() =>
    expect(sent('text/replace/preview')).toMatchObject([
      { view: 0, replacement: { pattern: 'Dagger|Sword', with: 'Knife' } },
    ]),
  )
  await expect.element(page.getByText('1 of 2')).toBeVisible()
  await page.getByRole('checkbox', { name: 'Item - Weapons - 200' }).click()
  await vi.waitFor(() =>
    expect(sent('text/replace/include')).toEqual([{ view: 0, run: 6, entries: [52], included: true }]),
  )
  await expect.element(page.getByText('2 of 2')).toBeVisible()

  // Another pattern isn't what the list shows
  await fields.last().fill('Fork')
  await fields.first().click()
  await expect.element(apply).toBeDisabled()
  await fields.last().fill('Knife')
  await fields.first().click()
  await apply.click()
  await vi.waitFor(() => expect(sent('text/replace/apply')).toEqual([{ view: 0, run: 6 }]))
  await expect.element(page.getByText('Changed 2')).toBeVisible()
})

test('a pattern that is no pattern', async () => {
  const { page } = await setup('replace', {
    'text/replace/state': () => null,
    'text/replace/preview': () => {
      throw new ApiError({ code: 'Invalid', message: 'No end of the group', details: null })
    },
  })
  await page.getByRole('textbox').first().fill('(')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('No end of the group')).toBeVisible()
})

test('syncing with other languages', async () => {
  const { page, sent } = await setup('sync', {
    'text/sync/run': () => ({ added: 1, changed: 2, messages: ['Synced Français'] }),
  })
  const sync = page.getByRole('button', { name: 'TEXT_LanguageSync_Action_Sync' })
  await expect.element(sync).toBeDisabled()
  // The source isn't one of the targets
  expect(page.getByRole('checkbox', { name: 'English' }).query()).toBeNull()
  await page.getByRole('checkbox', { name: 'TEXT_Sync_All_Languages' }).click()
  await page.getByRole('checkbox', { name: 'Deutsch' }).click()
  await sync.click()
  await vi.waitFor(() => expect(sent('text/sync/run')).toEqual([{ view: 0, source: 2, targets: [3] }]))
  await expect.element(page.getByText('Synced Français')).toBeVisible()
  await page.getByRole('checkbox', { name: 'TEXT_LanguageSync_Checkbox_Include_Default' }).click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { TextEditor_LanguageSync_IncludeDefaultEntries: true } }]),
  )
})

test('what isn’t translated', async () => {
  const file = { containerLabel: 'Item', fileLabel: 'Weapons', container: 'item', name: 'WeaponName.fmg' }
  const { page, sent } = await setup('coverage', {
    'text/coverage': () => [
      {
        language: 'French',
        title: 'Français',
        missing: 1,
        identical: 1,
        files: [{ ...file, missing: [100], identical: [200] }],
      },
    ],
    'project/navigate': () => null,
  })
  await page.getByRole('button', { name: 'TEXT_Coverage_Run' }).click()
  await vi.waitFor(() => expect(sent('text/coverage')).toEqual([{ source: 2 }]))
  await page.getByRole('button', { name: 'Français: 1 missing, 1 same' }).click()
  await page.getByRole('button', { name: 'Item/Weapons: 1, 1' }).click()
  // A missing one is only there in the language of the source
  await page.getByRole('button', { name: '100' }).click()
  await page.getByRole('button', { name: '200' }).click()
  await vi.waitFor(() =>
    expect(sent('project/navigate')).toEqual([
      'text/select/English/item/WeaponName.fmg/100',
      'text/select/French/item/WeaponName.fmg/200',
    ]),
  )
})

const wanted = { TextEditor_DataTransfer_Import_Scope: 1, TextEditor_DataTransfer_Import_Mode: 1 }

test('importing one of the exports', async () => {
  const { page, sent } = await setup(
    'transfer',
    {
      'text/exports': () => [stored('mine'), stored('theirs', { container: null })],
      'text/exports/rename': () => '/mods/new.json',
      'text/exports/archive': () => null,
      'text/import/load': () => plan,
      'text/import/apply': () => 'Imported',
    },
    wanted,
  )
  const importIt = page.getByRole('button', { name: 'TEXT_DataTransfer_Action_Import_Selected' })
  await expect.element(importIt).toBeDisabled()
  await page.getByRole('option', { name: /^mine/ }).click()
  await importIt.click()
  await vi.waitFor(() =>
    expect(sent('text/import/load')).toEqual([
      { view: 0, from: { kind: 'File', path: '/mods/mine.json' }, scope: 1, mode: 1 },
    ]),
  )
  // Without a preview it is done at once
  await vi.waitFor(() => expect(sent('text/import/apply')).toEqual([{ view: 0, id: 77 }]))

  await page.getByRole('button', { name: 'TEXT_DataTransfer_Action_Rename_Export' }).click()
  const dialog = screen.getByRole('dialog')
  await dialog.getByRole('textbox').fill('new')
  await dialog.getByRole('button', { name: 'TEXT_DataTransfer_Rename_Apply' }).click()
  await vi.waitFor(() => expect(sent('text/exports/rename')).toEqual([{ path: '/mods/mine.json', name: 'new' }]))
  await page.getByRole('option', { name: /^theirs/ }).click()
  await page.getByRole('button', { name: 'TEXT_DataTransfer_Action_Archive_Export' }).click()
  await vi.waitFor(() => expect(sent('text/exports/archive')).toEqual([{ path: '/mods/theirs.json' }]))
})

const result = (more: object) => ({ path: '/mods/a.json', exists: false, text: '{ "a": 1 }', message: 'Done', ...more })

test('exporting asks before it replaces a file', async () => {
  const { page, sent } = await setup('transfer', {
    'text/export/name': () => ({ name: 'item-english', problem: null }),
    'text/export/folder': () => '/mods',
    'text/export/run': (args) => result((args as { overwrite: boolean }).overwrite ? {} : { exists: true, text: '' }),
  })
  await page.getByRole('tab', { name: 'TEXT_DataTransfer_Tab_Export' }).click()
  await expect.element(page.getByPlaceholder('item-english')).toBeVisible()
  await page.getByRole('button', { name: 'TEXT_DataTransfer_Action_Export', exact: true }).click()
  await screen.getByRole('dialog').getByRole('button', { name: 'TEXT_DataTransfer_Action_Export' }).click()
  await vi.waitFor(() =>
    expect(sent('text/export/run')).toMatchObject([
      { view: 0, scope: 0, filter: 0, name: null, overwrite: false },
      { name: null, overwrite: true },
    ]),
  )
  await expect.element(page.getByText('Done')).toBeVisible()
  await expect.element(page.getByText('{ "a": 1 }')).toBeVisible()
})

test('an export from a menu asks for its name', async () => {
  const { api, sent } = backend({
    'text/export/name': () => ({ name: 'item-english', problem: null }),
    'text/export/run': () => result({}),
  })
  await exportTexts(api, 0, { scope: 2, filter: 1 })
  const field = screen.getByRole('dialog').getByRole('textbox')
  await expect.element(field).toHaveValue('item-english')
  await field.fill('mine')
  await screen.getByRole('button', { name: 'TEXT_Exporter_Modal_Action_Export' }).click()
  await vi.waitFor(() =>
    expect(sent('text/export/run')).toEqual([
      { view: 0, scope: 2, filter: 1, name: 'mine', quick: false, overwrite: false },
    ]),
  )
  await vi.waitFor(() => expect(screen.getByRole('dialog').query()).toBeNull())
})

test('a quick export doesn’t', async () => {
  const { api, sent } = backend(
    { 'text/export/run': () => result({}) },
    { TextEditor_Text_Export_Enable_Quick_Export: true },
  )
  await exportTexts(api, 0, { scope: 0, filter: 0 })
  expect(sent('text/export/run')).toMatchObject([{ name: null, quick: true }])
  expect(screen.getByRole('dialog').query()).toBeNull()
})

test('an import is shown before it is done', async () => {
  const { api, sent } = backend(
    { 'text/import/load': () => plan, 'text/import/plan': () => plan, 'text/import/apply': () => 'Imported' },
    { TextEditor_DataTransfer_Preview_Imports: true },
  )
  await importTexts(api, 0, { kind: 'Clipboard' }, { scope: 0, mode: 1 })
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByText('0 new, 300 other, 0 kept, 4 same')).toBeVisible()
  await expect.element(dialog.getByText('From menu, not item')).toBeVisible()
  await dialog.getByRole('button', { name: 'WeaponName.fmg [11]' }).click()
  await expect.element(dialog.getByText('~ 2: Knife → Blade')).toBeVisible()
  await expect.element(dialog.getByText('and 299 more')).toBeVisible()
  expect(sent('text/import/apply')).toEqual([])
  await dialog.getByRole('button', { name: 'TEXT_ImportPreview_Action_Apply' }).click()
  await vi.waitFor(() => expect(sent('text/import/apply')).toEqual([{ view: 0, id: 77 }]))
})

test('an import that changes nothing can’t be done', async () => {
  const same = { ...plan, changed: 0, files: [{ ...plan.files[0]!, changed: 0, rows: [] }] }
  const { api, sent } = backend(
    { 'text/import/load': () => same, 'text/import/plan': () => same, 'text/import/clear': () => null },
    { TextEditor_DataTransfer_Preview_Imports: true },
  )
  await importTexts(api, 0, { kind: 'Clipboard' }, { scope: 0, mode: 1 })
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByRole('button', { name: 'TEXT_ImportPreview_Action_Apply' })).toBeDisabled()
  await dialog.getByRole('button', { name: 'TEXT_ImportPreview_Action_Cancel' }).click()
  await vi.waitFor(() => expect(sent('text/import/clear')).toEqual([{ view: 0 }]))
})

test('the menus of the lists', async () => {
  const { api, sent } = backend(
    {
      'text/exports': () => [stored('mine')],
      'text/export/run': () => result({}),
      'text/import/load': () => plan,
      'text/import/apply': () => 'Imported',
      'text/sync/from': () => ({ added: 0, changed: 0, messages: [] }),
    },
    { TextEditor_Text_Export_Enable_Quick_Export: true },
  )
  find(
    transferMenu(api, 0, 'File'),
    'TEXT_Exporter_Header_Export_Text',
    'TEXT_Exporter_Action_Export_Unique',
  ).onselect?.()
  await vi.waitFor(() => expect(sent('text/export/run')).toMatchObject([{ scope: 1, filter: 2, quick: true }]))
  // The first menu asked for the exports
  await vi.waitFor(() =>
    expect(
      labels(
        find(transferMenu(api, 0, 'File'), 'TEXT_Importer_Header_Import_Text', 'TEXT_Importer_Header_Replace').items!,
      ),
    ).toContain('mine'),
  )
  find(
    transferMenu(api, 0, 'Entries'),
    'TEXT_Importer_Header_Import_Text',
    'TEXT_Importer_Header_Replace',
    'mine',
  ).onselect?.()
  await vi.waitFor(() => expect(sent('text/import/load')).toMatchObject([{ scope: 2, mode: 1 }]))

  const sources = [
    { container: 3, sources: [{ container: 9, language: 'Français', name: 'Objet' }] },
    { container: 4, sources: [] },
  ]
  expect(syncMenu(api, 0, sources, 4, null)).toEqual([])
  find(syncMenu(api, 0, sources, 3, 7), 'TEXT_LanguageSync_Header_Sync_With', 'Français: Objet').onselect?.()
  await vi.waitFor(() => expect(sent('text/sync/from')).toEqual([{ view: 0, target: 3, source: 9, fmg: 7 }]))
})

test('the menu Tools', async () => {
  const { api, sent } = backend({ 'platform/pick-folder': () => '/dump', 'text/dump': () => 6 })
  const menu = toolsMenu(api, 0, { ...panel, file: null })
  const kinds = find(menu, 'TEXT_DataTransfer_Menu_Header', 'TEXT_DataTransfer_Menu_Header_Export').items!
  expect(kinds.map((item) => item !== '-' && 'disabled' in item && item.disabled)).toEqual([false, true, false])
  find(menu, 'TEXT_Dumper_Header_Text_Dump...').onselect?.()
  await vi.waitFor(() => expect(sent('text/dump')).toEqual([{ folder: '/dump' }]))
})
