import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { ParamMergeState, ParamResolution } from '../../../bindings/ed-param/merge'
import Panel from './Panel.test.svelte'

setTexts({
  PARAM_AutoMerge_Delta_Merge_Diff_Game: ' (different game)',
  PARAM_AutoMerge_Delta_Merge_Diff_Param_Ver: ' (different param version)',
  PARAM_AutoMerge_ConflictResolution_UseSource: 'Use {0}',
  PARAM_Merge_Move_Up: 'Move {0} earlier',
  PARAM_Merge_Analyzed: '{0} {1} {2} {3}',
  PARAM_AutoMerge_Summary_Conflicts_Resolved_Unresolved: '{0} conflicts, {1} resolved, {2} unresolved',
})

async function setup(more: MockHandlers = {}) {
  let resolution: ParamResolution = { kind: 'Unresolved' }
  let stale = false
  const state = (): ParamMergeState => ({
    strategy: 'StopOnConflict',
    conflicts: 1,
    unresolved: resolution.kind === 'Unresolved' ? 1 : 0,
    filtered: 1,
    stale,
    sources: [],
    warnings: [],
    summary: { safeRows: 2, safeFields: 3, sources: 2, identicalFields: 0, safeGroups: 0, identicalGroups: 0 },
    rows: [
      {
        index: 42,
        resolved: resolution.kind !== 'Unresolved',
        superseded: false,
        fieldName: 'Power',
        conflict: {
          kind: 'FieldValue',
          param: 'NpcParam',
          id: 12,
          index: 0,
          rowName: 'Wolf',
          field: 'strength',
          vanilla: '8',
          candidates: [
            { sources: ['first'], value: '9', deleted: false },
            { sources: ['second'], value: '40', deleted: false },
          ],
          parent: null,
          resolution,
        },
      },
    ],
  })
  const mock = mockBackend({
    'param/merge/sources': () => ({
      projects: [],
      patches: [
        { name: 'diff A', version: '1.35.0.0', compatibility: 'Compatible' },
        { name: 'diff B', version: '1.35.0.0', compatibility: 'Compatible' },
        { name: 'old', version: '1.30.0.0', compatibility: 'OtherVersion' },
        { name: 'other', version: '1.10.0.0', compatibility: 'OtherGame' },
      ],
      sources: [],
      output: '',
      filesSupported: true,
    }),
    'param/merge/configure': () => null,
    'param/merge/analyse': () => 91,
    'param/merge/state': () => state(),
    'param/merge/choose': (args) => {
      resolution = args.resolution
      return null
    },
    'param/merge/import': () => ({ params: 1, changed: 1, added: 0, deleted: 0 }),
    'param/merge/clear': () => null,
    'platform/pick-files': () => ['a.bin', 'b.bin'],
    ...more,
  })
  const page = await render(Panel)
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const markStale = () => {
    stale = true
    mock.emit({
      kind: 'doc-changed',
      project: 7,
      docs: [2],
      version: 19,
      ids: 'All',
      cause: { kind: 'Edit', history: { editor: 'param', view: 0 } },
    })
  }
  return { page, sent, button, markStale }
}

test('a delta merge retains explicit order, conflicts stop import, choosing a source applies one plan', async () => {
  const { page, sent, button } = await setup()
  await page.getByRole('tab', { name: 'PARAM_Merge_Tab_Patches' }).click()
  await expect.element(page.getByRole('checkbox', { name: 'old [1.30.0.0] (different param version)' })).toBeVisible()
  await expect.element(page.getByRole('checkbox', { name: 'other [1.10.0.0] (different game)' })).toBeVisible()
  for (const name of ['diff B [1.35.0.0]', 'diff A [1.35.0.0]']) await page.getByRole('checkbox', { name }).click()
  await button('PARAM_Merge_Refresh').click()
  await expect.element(page.getByRole('checkbox', { name: '1 · diff B [1.35.0.0]' })).toBeChecked()
  await button('PARAM_AutoMerge_Analyze_Delta_Merge_Action').click()
  await expect.element(page.getByText('1 conflicts, 0 resolved, 1 unresolved')).toBeVisible()
  expect(sent('param/merge/analyse')).toEqual([
    { kind: 'Deltas', patches: ['diff B', 'diff A'], strategy: 'StopOnConflict' },
  ])
  const apply = button('PARAM_DirectMerge_Import_Merged_Changes')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await page.getByRole('combobox', { name: /PARAM_AutoMerge_ConflictTable_Resolution/ }).click()
  await page.getByRole('option', { name: 'Use second' }).click()
  await expect.element(page.getByText('1 conflicts, 1 resolved, 0 unresolved')).toBeVisible()
  expect(sent('param/merge/choose')).toEqual([{ id: 91, index: 42, resolution: { kind: 'UseSource', index: 1 } }])
  await apply.click()
  await vi.waitFor(() => expect(sent('param/merge/import')).toEqual([{ id: 91 }]))
})

test('order changes are persisted, manual edits commit on blur, stale analysis disables import', async () => {
  const { page, sent, button, markStale } = await setup()
  await button('PARAM_Merge_Pick_Files').click()
  await button('Move b.bin earlier').click()
  const sources = [
    { kind: 'File', path: 'b.bin' },
    { kind: 'File', path: 'a.bin' },
  ]
  await vi.waitFor(() => expect(sent('param/merge/configure').at(-1)).toEqual({ sources, output: '' }))
  await button('PARAM_DirectMerge_Analyze_Regulation_Files').click()
  await page.getByRole('combobox', { name: /PARAM_AutoMerge_ConflictTable_Resolution/ }).click()
  await page.getByRole('option', { name: /ConflictResolution_Manual/ }).click()
  const input = page.getByRole('textbox', { name: 'PARAM_AutoMerge_ConflictTable_Manual_Value' })
  await input.fill('31')
  await userEvent.keyboard('{Escape}')
  expect(sent('param/merge/choose')).toHaveLength(1)
  await input.fill('27')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(sent('param/merge/choose').at(-1)).toEqual({
      id: 91,
      index: 42,
      resolution: { kind: 'Manual', value: '27' },
    }),
  )
  markStale()
  await expect.element(page.getByText('PARAM_Merge_Stale')).toBeVisible()
  await expect.element(button('PARAM_DirectMerge_Import_Merged_Changes')).toHaveAttribute('aria-disabled', 'true')
})

async function resolved(handlers: MockHandlers) {
  const tools = await setup(handlers)
  const { page, button } = tools
  await button('PARAM_Merge_Pick_Files').click()
  await button('PARAM_DirectMerge_Analyze_Regulation_Files').click()
  await page.getByRole('combobox', { name: /PARAM_AutoMerge_ConflictTable_Resolution/ }).click()
  await page.getByRole('option', { name: 'Use second' }).click()
  await expect.element(page.getByText('1 conflicts, 1 resolved, 0 unresolved')).toBeVisible()
  return { ...tools, save: button('PARAM_DirectMerge_Save_Merged_Delta') }
}

test('an existing regulation requires a new review after cancel and only the confirmed file is replaced', async () => {
  let id = 300
  const { page, sent, button } = await resolved({
    'param/merge/review-export': () => ({ id: ++id, question: 'Replace merged.bin?' }),
    'param/merge/export': () => null,
  })
  await page.getByRole('textbox', { name: 'PARAM_DirectMerge_OutputPath' }).fill('merged.bin')
  await userEvent.keyboard('{Tab}')
  const save = button('PARAM_DirectMerge_Build_Regulation_Action')
  const dialog = screen.getByRole('dialog')
  await save.click()
  await expect.element(dialog.getByText('Replace merged.bin?')).toBeVisible()
  await dialog.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  expect(sent('param/merge/export')).toEqual([])
  await save.click()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Overwrite' }).click()
  const args = { id: 91, name: 'merged.bin', regulation: true }
  expect(sent('param/merge/review-export')).toEqual([args, args])
  await vi.waitFor(() => expect(sent('param/merge/export')).toEqual([{ ...args, review: 302, overwrite: true }]))
})

test('a conflict at publication reports the error without offering an overwrite or retry', async () => {
  const { page, sent, save } = await resolved({
    'param/merge/review-export': () => ({ id: 350, question: null }),
    'param/merge/export': () => {
      throw new ApiError({ code: 'Conflict', message: 'A competing writer created this file', details: null })
    },
  })
  await save.click()
  await expect.element(page.getByText('A competing writer created this file')).toBeVisible()
  expect(sent('param/merge/export')).toEqual([
    { id: 91, name: 'auto_merged', regulation: false, review: 350, overwrite: false },
  ])
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
})

test('editing the output while review is pending discards the outdated question', async () => {
  let finish!: () => void
  const gate = new Promise<void>((ready) => (finish = ready))
  const { page, sent, save } = await resolved({
    'param/merge/review-export': async () => {
      await gate
      return { id: 380, question: 'Replace the old destination?' }
    },
  })
  await save.click()
  await vi.waitFor(() => expect(sent('param/merge/review-export')).toHaveLength(1))
  await page.getByRole('textbox', { name: 'PARAM_AutoMerge_Delta_Merge_Output_Filename_Header' }).fill('different')
  await userEvent.keyboard('{Tab}')
  finish()
  await expect.element(save).not.toHaveAttribute('aria-disabled', 'true')
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
  expect(sent('param/merge/export')).toEqual([])
})

test('a project edit during an overwrite dialog prevents confirmation of the stale analysis', async () => {
  const { page, sent, save, markStale } = await resolved({
    'param/merge/review-export': () => ({ id: 390, question: 'Replace the reviewed patch?' }),
  })
  await save.click()
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByText('Replace the reviewed patch?')).toBeVisible()
  markStale()
  await expect.element(page.getByText('PARAM_Merge_Stale')).toBeInTheDocument()
  await dialog.getByRole('button', { name: 'PARAM_DeltaPatcher_Overwrite' }).click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('param/merge/export')).toEqual([])
})
