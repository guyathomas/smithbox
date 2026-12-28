/**
 * What menus, shortcuts and links start. No page shows what came of it, so the log does; what was left out is also shown in
 * a dialog.
 */
import { mount, unmount, type Component } from 'svelte'
import { platform, type ProjectApi, type Task } from '$lib/api'
import { afterSelecting, isDialogOpen, t } from '$lib/kit'
import { report as log } from '$lib/shell'
import type { CsvSource, NamesFormat, NamesFrom, TransferReport } from '../../../bindings/ed-param/data_transfer'
import type { RowNameScope } from '../../../bindings/ed-tools/row_names'
import { allLines, draftOf, intoOf, refusal, type RowKind } from './state.svelte'

export interface Target {
  api: ProjectApi
  view: number
}

const act = (done: Promise<unknown>) => void done.catch(log)

/** `onclose` takes the dialog away; the component calls it once it is closed. */
async function show<P extends object>(load: Promise<{ default: Component<P & { onclose: () => void }> }>, props: P) {
  const { default: Content } = await load
  if (isDialogOpen()) return
  const shown = mount(Content, {
    target: document.body,
    // After the dialog gave the focus back
    props: { ...props, onclose: () => setTimeout(() => void unmount(shown)) },
  })
}

export const showReport = (report: TransferReport) => show(import('./ReportDialog.svelte'), { report })

async function run(start: () => Task<TransferReport>) {
  const report = await start().done
  if (report.notes.length || report.files.length) await showReport(report)
}

export const pickFolder = (place: string, title = 'PARAM_DataTransfer_Dialog_Select_Folder', folder = '') =>
  // The place the dialog was left at would come before the folder
  platform.pickFolder({ title: t(title), ...(folder ? { folder } : { place }) })

export const pickCsv = () =>
  platform.pickFile({
    title: t('PARAM_DataTransfer_Dialog_Select_File'),
    filters: [{ name: 'CSV', extensions: ['csv', 'txt'] }],
    place: 'param-csv-import',
  })

/** The param that a view shows. */
async function shown({ api, view }: Target): Promise<{ param: number; name: string }> {
  const { param, paramName } = await api.call('param/csv/panel', { view })
  if (param === null) throw refusal(t('PARAM_CSV_No_Param_Selected'))
  return { param, name: paramName }
}

/** Without a field all of them. */
async function sourceOf(at: Target, rows: RowKind, field?: string): Promise<{ source: CsvSource; name: string }> {
  const { param, name } = await shown(at)
  const source: CsvSource = {
    param,
    rows: rows === 'Selected' ? { kind: rows, view: at.view } : { kind: rows },
    fields: field === undefined ? { kind: 'All' } : { kind: 'One', field },
  }
  return { source, name }
}

/** `Export to Window`. */
export const openExport = (at: Target, rows: RowKind, field?: string) =>
  act(
    afterSelecting(async () =>
      show(import('./ExportDialog.svelte'), { api: at.api, field, ...(await sourceOf(at, rows, field)) }),
    ),
  )

/** An export that was too long to show. */
export async function saveKept(api: ProjectApi, kept: number) {
  const folder = await pickFolder('param-csv-export')
  if (folder !== null) await run(() => api.startTask('param/csv/save-kept', { kept, folder }))
}

async function saveNow(at: Target, rows: RowKind, field?: string) {
  const { source } = await sourceOf(at, rows, field)
  const folder = await pickFolder('param-csv-export')
  if (folder !== null) await run(() => at.api.startTask('param/csv/save', { source, folder, file: null }))
}
export const saveExport = (at: Target, rows: RowKind, field?: string) =>
  act(afterSelecting(() => saveNow(at, rows, field)))

async function saveAllNow({ api }: Target, modified: boolean) {
  const folder = await pickFolder('param-csv-export')
  if (folder !== null) await run(() => api.startTask('param/csv/save-all', { folder, modified }))
}
export const saveAll = (at: Target, modified: boolean) => act(saveAllNow(at, modified))

/** The window that imports what is typed or pasted. */
export const openImport = (at: Target, field?: string) =>
  act(shown(at).then(({ param, name }) => show(import('./ImportDialog.svelte'), { api: at.api, param, name, field })))

async function importFileNow(at: Target, field?: string) {
  const { param } = await shown(at)
  const path = await pickCsv()
  if (path === null) return
  // The options for lines aren't settings, and nothing here would show them
  const into = intoOf(field, allLines)
  await run(() => at.api.startTask('param/csv/import', { param, from: { kind: 'File', path }, into }))
}
export const importFile = (at: Target, field?: string) => act(importFileNow(at, field))

/** Where the names come from. Null when the user picked nothing. */
export async function pickNames(kind: Exclude<NamesFrom['kind'], 'App'>): Promise<NamesFrom | null> {
  if (kind === 'Csv') {
    const file = await pickCsv()
    return file === null ? null : { kind, file }
  }
  const folder = await pickFolder('param-row-names', 'PARAM_RowNames_Dialog_Select_Folder')
  return folder === null ? null : { kind, folder }
}

async function importNamesNow(at: Target, from: NamesFrom | Exclude<NamesFrom['kind'], 'App'>, all: boolean) {
  const param = all ? null : (await shown(at)).param
  const picked = typeof from === 'string' ? await pickNames(from) : from
  if (picked) await run(() => at.api.startTask('param/names/import', { param, from: picked }))
}
export const importNames = (...args: Parameters<typeof importNamesNow>) => act(importNamesNow(...args))

async function exportNamesNow(at: Target, format: NamesFormat, all: boolean) {
  const param = all ? null : (await shown(at)).param
  const folder = await pickFolder('param-row-names', 'PARAM_RowNames_Dialog_Select_Folder')
  if (folder !== null) await run(() => at.api.startTask('param/names/export', { folder, format, param }))
}
export const exportNames = (...args: Parameters<typeof exportNamesNow>) => act(exportNamesNow(...args))

async function generateNow({ api, view }: Target, scope: RowNameScope) {
  const options = { ...draftOf(api.id).names.generated }
  await api.startTask('param/names/generate', { view, scope, options, apply: true }).done
}
/** Gives the names at once, with the options of the page. */
export const generateNames = (at: Target, scope: RowNameScope) => act(afterSelecting(() => generateNow(at, scope)))

export type ReferenceEdit = 'Rows' | 'Texts' | 'RowTexts' | 'Give'
export type NameEdit = 'Prepend' | 'Append' | 'Remove' | 'Insert' | 'Replace' | 'Alias' | ReferenceEdit

/** Asks for what the edit needs. It is for the rows that are selected now. */
export const openNameEdit = (at: Target, edit: NameEdit) =>
  act(
    afterSelecting(async () => {
      const rows = await at.api.call('param/rows/selected', { view: at.view })
      if (rows.length) await show(import('./NamesDialog.svelte'), { api: at.api, view: at.view, rows, edit })
    }),
  )

export const clearNames = ({ api, view }: Target) =>
  act(afterSelecting(() => api.call('param/names/adjust', { view, rows: null, adjust: { kind: 'Clear' } })))
