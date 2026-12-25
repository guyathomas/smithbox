import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { BinderSearchState } from '../../bindings/ed-files/search'
import type { FileViewState, ReadFile, ShownFile } from '../../bindings/ed-files/views'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import Panel from './Panel.test.svelte'
import Exporter from './tools/Exporter.svelte'
import Search from './tools/Search.svelte'
import Unpacker from './tools/Unpacker.svelte'
import FileList from './ui/FileList.svelte'
import Item from './ui/Item.svelte'

setTexts({
  FILE_Bookmarks_Header: 'Bookmarks ({0})',
  FILE_Actions_Open_In_Editor: 'Open in {0}',
  FILE_FileExporter_Export_Selected_Files: 'Export files ({0})',
  FILE_FileExporter_Export_Selected_Internal: 'Export entries ({0})',
  FILE_BinderSearch_Result_Count: '{0} in {1}',
  FILE_BinderSearch_Scope: 'In {0}',
  FILE_ItemViewer_MainFile_Path: 'Path: {0}',
})

const read: ReadFile = {
  lines: ['Read from: archive', 'Size: 5 KB'],
  size: 5120,
  isOnDisk: false,
  error: null,
  hasEntries: true,
  hasTextures: true,
  pickedEntries: 1,
  entry: 'c0000.tpf',
  texture: null,
  preview: '1/a',
}
const file: ShownFile = {
  id: 3,
  path: '/chr/c0000.chrbnd.dcx',
  name: 'c0000.chrbnd',
  stem: 'c0000',
  origin: 'Game',
  bookmarked: false,
  opens: { title: 'FILE_Actions_Editor_Model', link: 'model/load/c0000' },
  read,
}
const state: FileViewState = { folder: '/chr', picked: 1, file, reveal: null }

let project = 900
async function setup(of: Component<Record<string, never>>, now: Partial<FileViewState> = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'file/tree': [
      { id: 1, cells: ['chr', '/chr', '1', '', '', '', ''], open: true },
      {
        id: 3,
        cells: ['c0000.chrbnd', file.path, '', '', '', 'FILE_Actions_Editor_Model', 'model/load/c0000'],
        depth: 1,
      },
      { id: 4, cells: ['mine.lua', '/chr/mine.lua', '', '1', '1', '', ''], depth: 1, vanilla: 'Added' },
    ],
    'file/entries': [
      { id: 10, cells: ['c0000.tpf', 'c0000.tpf'] },
      { id: 11, cells: ['inner.anibnd', 'inner.anibnd'], open: false },
    ],
    'file/textures': [{ id: 20, cells: ['c0000_a'] }],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'file/view/state': () => ({ ...state, ...now }),
    'file/update': () => null,
    'file/bookmarks': () => ['/chr/', '/a.bin'],
    'file/preview': () => ({ kind: 'Text', text: 'local x = 1', language: 'Lua' }),
    'file/export': () => ({ folder: 'C:\\out', exported: 1, skipped: 0, failed: ['b.bin is bad'], message: 'Done' }),
    'file/export/folder': () => 'C:\\project',
    'settings/get': () => ({ ExtractDirectory: '', FileBrowser_Export_Overwrite: true }),
    'settings/set': () => null,
    'project/navigate': () => null,
    ...more,
  })
  const page = await render(Panel, { of, project: ++project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { page, mock, sent }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })

test('the menu of a file and of a folder', async () => {
  const { page, sent } = await setup(FileList)
  await vi.waitFor(() => expect(sent('file/update')).toEqual([false]))
  const row = page.getByRole('treeitem', { name: /c0000/ })
  await row.click({ button: 'right' })
  await item('Open in FILE_Actions_Editor_Model').click()
  expect(sent('project/navigate')).toEqual(['model/load/c0000'])
  await row.click({ button: 'right' })
  await expect.element(item('FILE_Actions_Show_In_Explorer')).toHaveAttribute('aria-disabled', 'true')
  await item('FILE_Actions_Export').click()
  await vi.waitFor(() => expect(sent('file/export')).toEqual([{ view: 0, what: 'File', path: file.path }]))

  // The project has this one already
  await page.getByRole('treeitem', { name: /mine/ }).click({ button: 'right' })
  await expect.element(item('FILE_Actions_Copy_To_Project')).toHaveAttribute('aria-disabled', 'true')
  await item('FILE_Bookmarks_Remove').click()
  await page.getByRole('treeitem', { name: 'chr', exact: true }).click({ button: 'right' })
  await item('FILE_Bookmarks_Add').click()
  await vi.waitFor(() =>
    expect(sent('platform/write-clipboard').length + sent('file/bookmark/toggle').length).toBeGreaterThanOrEqual(2),
  )
})

test('bookmarks, folders of the file and only the files of the project', async () => {
  const { page, sent } = await setup(FileList, {}, { 'file/bookmark/go': () => null, 'file/view/go': () => true })
  await page.getByRole('button', { name: 'Bookmarks (2)' }).click()
  await page.getByRole('button', { name: '/chr/', exact: true }).click()
  expect(sent('file/bookmark/go')).toEqual([{ view: 0, path: '/chr/' }])
  const folders = page.getByRole('navigation')
  await folders.getByRole('button', { name: 'chr' }).click()
  await folders.getByRole('button', { name: '/' }).click()
  expect(sent('file/view/go')).toEqual([
    { view: 0, path: '/chr/', key: null },
    { view: 0, path: '/', key: null },
  ])
  await page.getByRole('button', { name: 'FILE_List_Options' }).click()
  await screen.getByRole('menuitemcheckbox', { name: 'FILE_FileList_Project_Files_Only' }).click()
  await vi.waitFor(() => expect(JSON.stringify(sent('list/refresh'))).toContain('"own":true'))
})

test('a file that is not read yet is read once', async () => {
  const { page, sent, mock } = await setup(Item, { file: { ...file, read: null } }, { 'file/view/read': () => null })
  await expect.element(page.getByText('Path: /chr/c0000.chrbnd.dcx')).toBeVisible()
  await vi.waitFor(() => expect(sent('file/view/read')).toEqual([{ view: 0 }]))
  mock.emit({ kind: 'view-changed', project, editor: 'file', view: 0, change: 'Selection' })
  await new Promise((resolve) => setTimeout(resolve, 60))
  expect(sent('file/view/read')).toHaveLength(1)
})

test('what is in a file, its preview and an export', async () => {
  const { page, sent } = await setup(Item, {}, { 'file/view/toggle': () => null })
  await expect.element(page.getByText('Size: 5 KB')).toBeVisible()
  await expect.element(page.getByText('local x = 1')).toBeVisible()
  await page.getByRole('treeitem', { name: 'inner.anibnd' }).click()
  await userEvent.keyboard('{ArrowRight}')
  await vi.waitFor(() => expect(sent('file/view/toggle')).toEqual([{ view: 0, id: 11, open: true }]))

  await page.getByRole('button', { name: 'Export entries (1)' }).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('Done')
  await expect.element(page.getByText('b.bin is bad')).toBeVisible()
  expect(sent('file/export')).toEqual([{ view: 0, what: 'Entries', path: null }])
  // No texture is selected
  await expect
    .element(page.getByRole('button', { name: 'FILE_FileExporter_Export_Texture_File' }))
    .toHaveAttribute('aria-disabled', 'true')
})

test('a texture as a picture', async () => {
  const pixels = new Uint8Array(8 + 2 * 1 * 4).fill(255)
  new DataView(pixels.buffer).setUint32(0, 2, true)
  new DataView(pixels.buffer).setUint32(4, 1, true)
  const { page } = await setup(
    Item,
    { file: { ...file, read: { ...read, texture: 'c0000_a' } } },
    {
      'file/preview': () => ({ kind: 'Picture', about: 'c0000_a (format 9)' }),
      'file/preview/picture': () => pixels.buffer,
    },
  )
  await expect.element(page.getByRole('img', { name: 'c0000_a (format 9)' })).toBeVisible()
  expect(page.container.querySelector('canvas')?.width).toBe(2)
})

test('searching in binders', async () => {
  let answer: BinderSearchState | null = null
  const { page, sent } = await setup(
    Search,
    {},
    {
      'file/search/state': () => answer,
      'file/search': () => {
        const results = [{ path: file.path, key: 'a.anibnd|b.hkx', texture: null }]
        answer = { folder: '/chr', isFull: false, done: 1, count: 1, results }
        return null
      },
      'file/view/go': () => true,
    },
  )
  await expect.element(page.getByText('In /chr')).toBeVisible()
  const run = page.getByRole('button', { name: 'FILE_BinderSearch_Run' })
  await expect.element(run).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('textbox').fill('hkx')
  await run.click()
  await expect.element(page.getByRole('status')).toHaveTextContent('1 in /chr')
  await page.getByRole('button', { name: /a\.anibnd\s+>\s+b\.hkx/ }).click()
  expect(sent('file/search')).toEqual([{ view: 0, text: 'hkx', exact: false, textures: true }])
  expect(sent('file/view/go')).toEqual([{ view: 0, path: file.path, key: 'a.anibnd|b.hkx' }])
})

test('the export tool', async () => {
  const { page, sent } = await setup(Exporter, { folder: null })
  await expect.element(page.getByRole('textbox')).toHaveValue('C:\\project')
  const button = (name: string) => page.getByRole('button', { name })
  await expect.element(button('FILE_FileExporter_Export_Folder')).toHaveAttribute('aria-disabled', 'true')
  await button('FILE_FileExporter_Export_Unpacked').click()
  expect(sent('file/export')).toEqual([{ view: 0, what: 'Unpacked', path: null }])
  await page.getByRole('checkbox', { name: 'FILE_FileExporter_Overwrite' }).click()
  await page.getByRole('textbox').fill('"D:\\out"')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([
      { values: { FileBrowser_Export_Overwrite: false } },
      { values: { ExtractDirectory: 'D:\\out' } },
    ]),
  )
})

test('unpacking some folders and removing the files again', async () => {
  const { page, sent } = await setup(
    Unpacker,
    {},
    {
      'file/unpack/folder': () => 'C:\\game',
      'file/unpack/folders': () => [
        { name: '/', files: 2 },
        { name: '/chr', files: 1761 },
      ],
      'file/unpack/state': () => ({
        running: null,
        summary: 'Unpacked 2 files',
        failed: [{ path: '/chr/x.bin', error: 'It is gone' }],
      }),
      'file/unpack': () => null,
      'file/unpack/question': () => 'Delete 2 files?',
      'file/unpack/delete': () => null,
    },
  )
  await expect.element(page.getByRole('status')).toHaveTextContent('Unpacked 2 files')
  await expect.element(page.getByText('/chr/x.bin')).toBeVisible()
  await page.getByRole('checkbox', { name: /^\/chr/ }).click()
  await page.getByRole('button', { name: 'FILE_FileUnpacker_Unpack', exact: true }).click()
  await vi.waitFor(() => expect(sent('file/unpack')).toEqual([{ folders: ['/'] }]))
  await page.getByRole('button', { name: 'FILE_FileUnpacker_Delete' }).click()
  const box = screen.getByRole('dialog')
  await expect.element(box.getByText('Delete 2 files?')).toBeVisible()
  expect(sent('file/unpack/delete')).toHaveLength(0)
  await box.getByRole('button', { name: 'FILE_FileUnpacker_Delete' }).click()
  await vi.waitFor(() => expect(sent('file/unpack/delete')).toHaveLength(1))
})
