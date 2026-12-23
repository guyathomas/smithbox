import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { PatchPreview } from '../../../bindings/ed-param/delta_patcher'
import Panel from './Panel.test.svelte'

setTexts({
  PARAM_DeltaPatcher_Import_Result: '{0}: {1} {2} {3} {4}',
  PARAM_DeltaPatcher_Preview_Param_Change_Count: 'Changed: {0}',
  PARAM_DeltaPatcher_Delete_Question: 'Delete {0}?',
  PARAM_DeltaPatcher_Log_Export_PASS: 'Saved {0}',
  PARAM_DeltaPatcher_Hidden_Patches: 'Hidden: {0}',
})

const preview: PatchPreview = {
  preview: 40,
  name: 'balance',
  game: 'SDT',
  version: '13010000',
  params: 2,
  isForeign: false,
}
const refused = (code: 'Conflict' | 'Refused' | 'Invalid', message: string) =>
  new ApiError({ code, message, details: null })

let nextProject = 1

async function setup(more: MockHandlers = {}, project = nextProject++) {
  const selected = { project, editor: 'param', view: 2, change: 'Selection' } as const
  const lists = fakeLists(
    {
      'param/delta/files': [
        { id: 5, cells: ['General'], heading: true, open: true },
        { id: 6, cells: ['balance [1.06.0.0000]', 'balance', 'mine', '', ''] },
        { id: 7, cells: ['broken', 'broken', '', '', 'EOF'] },
      ],
      'param/delta/preview': [
        { id: 100, cells: ['NpcParam', 'mixed', ''], open: true },
        { id: 101, cells: ['[Modified] ID=1 (Wolf)', 'on', ''], depth: 1 },
        { id: 102, cells: ['[Added] Group ID=2 (1 rows)', 'off', 'group'], depth: 1, open: false },
        { id: 103, cells: ['Row 0 (a)', '', ''], depth: 2 },
      ],
    },
    () => mock.emit({ kind: 'view-changed', ...selected }),
  )
  const mock = mockBackend({
    ...lists.handlers,
    'param/delta/files/read': () => null,
    'param/delta/files/panel': () => ({ selected: lists.active, hidden: 0 }),
    'param/delta/files/rename': () => null,
    'param/delta/files/delete': () => null,
    'param/delta/preview/import': () => preview,
    'param/delta/preview/export': () => preview,
    'param/delta/preview/switch': () => 1,
    'param/delta/preview/expand': () => null,
    'param/delta/preview/close': () => null,
    'param/delta/import': () => ({ params: 1, changed: 2, added: 3, deleted: 4 }),
    'param/delta/export': () => null,
    'param/rows/panel': () => ({ param: 7, paramName: 'NpcParam', selected: 3, docs: [7] }) as never,
    'settings/get': () => ({ ParamEditor_DeltaPatcher_Import_Added_Rows: true }),
    'settings/set': () => null,
    ...more,
  })
  const page = await render(Panel, { project })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name: new RegExp(`^${name}`) })
  const dialog = page.getByRole('dialog')
  return { page, sent, button, dialog, file: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

test('a patch is looked at, switched off in part, and imported', async () => {
  const { page, sent, dialog, file } = await setup()
  await file('balance').dblClick()
  await expect.element(dialog.getByText('Changed: 2')).toBeVisible()
  expect(sent('param/delta/preview/import')).toEqual([{ file: 6 }])

  const boxes = dialog.getByRole('checkbox')
  await expect.element(boxes.nth(2)).toBeInTheDocument()
  expect(boxes.elements().map((box) => (box as HTMLInputElement).indeterminate)).toEqual([true, false, false])
  await dialog.getByRole('checkbox', { name: /Modified/ }).click()
  await expect.element(dialog.getByText('Changed: 1 / 2')).toBeVisible()
  // By keyboard, and a double click opens
  await dialog.getByText(/Added. Group/).click()
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('param/delta/preview/switch')).toEqual([
      { preview: 40, line: 101, on: false },
      { preview: 40, line: 102, on: true },
    ]),
  )
  await dialog.getByText(/Added. Group/).dblClick()
  await vi.waitFor(() => expect(sent('param/delta/preview/expand')).toEqual([{ preview: 40, line: 102, open: true }]))

  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Preview_Action_Import' }).click()
  await expect.element(page.getByText('balance: 1 2 3 4')).toBeVisible()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('param/delta/import')).toEqual([{ preview: 40, mode: 'Conditional' }])
})

test('nothing is applied when nothing is on, or after Cancel', async () => {
  const { sent, button, dialog, file } = await setup({ 'param/delta/preview/switch': () => 0 })
  await expect.element(button('PARAM_DeltaPatcher_Action_Import_Delta')).toHaveAttribute('aria-disabled', 'true')
  await file('balance').click()
  await expect.element(button('PARAM_DeltaPatcher_Action_Import_Delta')).not.toHaveAttribute('aria-disabled', 'true')
  await button('PARAM_DeltaPatcher_Action_Import_Delta').click()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Preview_Action_Disable_All' }).click()
  const accept = dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Preview_Action_Import' })
  await expect.element(accept).toHaveAttribute('aria-disabled', 'true')
  await userEvent.keyboard('{Escape}')
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('param/delta/preview/close')).toEqual([{ preview: 40 }])
  expect(sent('param/delta/import')).toEqual([])
})

test('an import that fails keeps the preview', async () => {
  const fails = () => {
    throw refused('Refused', 'too many rows')
  }
  const { page, dialog, file } = await setup({ 'param/delta/import': fails })
  await file('balance').dblClick()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Preview_Action_Import' }).click()
  await expect.element(dialog.getByText('too many rows')).toBeVisible()
  await expect.element(page.getByText('balance: 1')).not.toBeInTheDocument()
})

test('a patch gets another name, or is deleted after a question', async () => {
  const { page, sent, dialog, file } = await setup()
  await file('balance').click({ button: 'right' })
  await page.getByRole('menuitem', { name: /PARAM_DeltaPatcher_ImportContext_Header_Edit/ }).click()
  await dialog.getByRole('textbox', { name: 'PARAM_DeltaPatcher_ImportContext_Name' }).fill('better')
  // Leaving a field doesn't apply the dialog
  await dialog.getByRole('textbox', { name: 'PARAM_DeltaPatcher_ImportContext_Tag' }).click()
  expect(sent('param/delta/files/rename')).toEqual([])
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_ImportContext_Action_Update' }).click()
  await vi.waitFor(() => expect(sent('param/delta/files/rename')).toEqual([{ file: 6, name: 'better', tag: 'mine' }]))
  await expect.element(dialog).not.toBeInTheDocument()

  await file('broken').click({ button: 'right' })
  const edit = page.getByRole('menuitem', { name: /PARAM_DeltaPatcher_ImportContext_Header_Edit/ })
  await expect.element(edit).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('menuitem', { name: /PARAM_DeltaPatcher_ImportContext_Action_Delete/ }).click()
  await expect.element(dialog.getByText('Delete broken?')).toBeVisible()
  expect(sent('param/delta/files/delete')).toEqual([])
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_ImportContext_Action_Delete' }).click()
  await vi.waitFor(() => expect(sent('param/delta/files/delete')).toEqual([{ file: 7 }]))
})

test('patches of other games can be shown', async () => {
  const none = { list: 1, version: 1, count: 0, docs: [] }
  const { page, sent, button } = await setup({
    'list/open': () => none,
    'list/refresh': () => none,
    'list/window': () => ({ list: 1, version: 1, count: 0, first: 0, rows: [] }),
    'param/delta/files/panel': () => ({ selected: null, hidden: 3 }),
  })
  await expect.element(page.getByText('Hidden: 3')).toBeVisible()
  await button('PARAM_DeltaPatcher_Checkbox_Display_All').click()
  await vi.waitFor(() =>
    expect(sent('settings/set')).toEqual([{ values: { ParamEditor_DeltaPatcher_Import_Display_All_Entries: true } }]),
  )
})

test('an export asks before it overwrites, and keeps what was typed', async () => {
  const project = nextProject++
  const exists: MockHandlers = {
    'param/delta/preview/export': ({ name, overwrite }) => {
      if (!name) throw refused('Invalid', 'No name')
      if (!overwrite) throw refused('Conflict', 'Overwrite balance.json?')
      return preview
    },
  }
  const first = await setup(exists, project)
  await first.page.getByRole('tab', { name: 'PARAM_DeltaPatcher_Tab_Export' }).click()
  const start = first.button('PARAM_DeltaPatcher_Action_Export_Delta')
  await start.click()
  await expect.element(first.page.getByText('No name')).toBeVisible()
  await first.page.getByRole('textbox', { name: 'PARAM_DeltaPatcher_Header_Filename' }).fill('balance')
  await start.click()
  await expect.element(first.dialog.getByText('Overwrite balance.json?')).toBeVisible()
  await first.dialog.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await expect.element(first.dialog).not.toBeInTheDocument()
  expect(first.sent('param/delta/preview/export')).toHaveLength(2)
  await first.page.unmount()

  const { page, sent, button, dialog } = await setup(exists, project)
  await expect.element(page.getByRole('textbox', { name: 'PARAM_DeltaPatcher_Header_Filename' })).toHaveValue('balance')
  await button('PARAM_DeltaPatcher_Action_Export_Delta').click()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Overwrite' }).click()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Preview_Action_Export' }).click()
  await expect.element(page.getByText('Saved balance')).toBeVisible()
  const asked = { view: 2, name: 'balance', tag: '', params: 'Selected', rows: 'Selected' }
  expect(sent('param/delta/preview/export')).toEqual([
    { ...asked, overwrite: false },
    { ...asked, overwrite: true },
  ])
  // It was agreed to already
  expect(sent('param/delta/export')).toEqual([{ preview: 40, overwrite: true }])
})

test('a double click anywhere on a line opens it', async () => {
  const { sent, dialog, file } = await setup()
  await file('balance').dblClick()
  const line = dialog.getByRole('treeitem', { name: /Added. Group/ })
  await expect.element(line).toBeVisible()
  const { width, height } = line.element().getBoundingClientRect()
  for (const x of [3, width - 3]) await line.dblClick({ position: { x, y: height / 2 } })
  await vi.waitFor(() =>
    expect(sent('param/delta/preview/expand')).toEqual([
      { preview: 40, line: 102, open: true },
      { preview: 40, line: 102, open: true },
    ]),
  )
  // There is nothing in this one, so it is switched
  await dialog.getByText(/Modified. ID=1/).dblClick()
  await vi.waitFor(() => expect(sent('param/delta/preview/switch')).toEqual([{ preview: 40, line: 101, on: false }]))
  // The box and the arrow do only what they do for a click
  await dialog.getByRole('checkbox', { name: /Added. Group/ }).dblClick()
  expect(sent('param/delta/preview/expand')).toHaveLength(2)
})

test('the button imports the patch that was selected last', async () => {
  let selected = 6
  const { sent, button, file } = await setup({
    'param/delta/files/panel': async () => {
      const answer = { selected, hidden: 0 }
      await new Promise((done) => setTimeout(done, 200))
      return answer
    },
    'list/select': ({ rows }) => {
      selected = (rows as { id: number }).id
      return null
    },
  })
  await expect.element(button('PARAM_DeltaPatcher_Action_Import_Delta')).not.toHaveAttribute('aria-disabled', 'true')
  await file('broken').click()
  await button('PARAM_DeltaPatcher_Action_Import_Delta').click()
  await vi.waitFor(() => expect(sent('param/delta/preview/import')).toEqual([{ file: 7 }]))
})

test('a patch that is still read when the user leaves is not shown', async () => {
  let read = () => {}
  const { page, sent, dialog, file } = await setup({
    'param/delta/preview/import': () => new Promise<PatchPreview>((done) => (read = () => done(preview))),
    // It comes too late
    'task/cancel': () => null,
  })
  await file('balance').dblClick()
  await vi.waitFor(() => expect(sent('param/delta/preview/import')).toHaveLength(1))
  await page.getByRole('tab', { name: 'PARAM_DeltaPatcher_Tab_Export' }).click()
  await vi.waitFor(() => expect(sent('task/cancel')).toHaveLength(1))
  read()
  await vi.waitFor(() => expect(sent('param/delta/preview/close')).toEqual([{ preview: 40 }]))
  await expect.element(dialog).not.toBeInTheDocument()
})
