import { mount, unmount, type Component } from 'svelte'
import { callApp, platform, type ProjectApi } from '$lib/api'
import { confirm, t } from '$lib/kit'
import type {
  ExportModifier,
  ExportType,
  FmgImportType,
  ImportBehavior,
  TextExportResult,
  TextImportFrom,
} from '../../../bindings/ed-text/tools'
import { exportsOf, formsOf } from './state.svelte'

/** Shows a dialog that is gone when it is closed. */
function show<Props extends { onclose: () => void }>(dialog: Component<Props>, props: Omit<Props, 'onclose'>) {
  const shown = mount(dialog, {
    target: document.body,
    // After the dialog gave the focus back
    props: { ...props, onclose: () => setTimeout(() => void unmount(shown)) } as unknown as Props,
  })
}

export interface What {
  scope: ExportType
  filter: ExportModifier
}

/**
 * Writes the export. Without a name it gets the one Rust makes up. Asks before it replaces a file, and gives null when the
 * user doesn't want that.
 */
export async function write(
  api: ProjectApi,
  view: number,
  what: What,
  name: string | null,
  quick = false,
): Promise<TextExportResult | null> {
  const run = (overwrite: boolean) => api.startTask('text/export/run', { view, ...what, name, quick, overwrite }).done
  let result = await run(false)
  if (result.exists) {
    const yes = await confirm({
      title: t('TEXT_Exporter_Header_Export_Text'),
      text: `${t('TEXT_Exporter_Export_Text_Exists_Overwrite')}\n\n${result.path}`,
      accept: t('TEXT_DataTransfer_Action_Export'),
      cancel: t('TEXT_Exporter_Modal_Action_Close'),
      danger: true,
    })
    if (!yes) return null
    result = await run(true)
  }
  formsOf(api.id, view).output = result.text
  void exportsOf(api).refresh()
  return result
}

/** For the menus: asks for the name, or doesn't with Quick Export. */
export async function exportTexts(api: ProjectApi, view: number, what: What) {
  const key = 'TextEditor_Text_Export_Enable_Quick_Export'
  if ((await callApp('settings/get', { keys: [key] }))[key]) {
    await write(api, view, what, null, true)
    return
  }
  const { default: ExportDialog } = await import('./ExportDialog.svelte')
  show(ExportDialog, { api, view, what })
}

export interface How {
  scope: FmgImportType
  mode: ImportBehavior
}

/** Shows first what it would do, unless the user has turned that off. */
export async function importTexts(api: ProjectApi, view: number, from: TextImportFrom, how: How) {
  const plan = await api.startTask('text/import/load', { view, from, ...how }).done
  const key = 'TextEditor_DataTransfer_Preview_Imports'
  if ((await callApp('settings/get', { keys: [key] }))[key]) {
    const { default: ImportPreview } = await import('./ImportPreview.svelte')
    show(ImportPreview, { api, view, plan })
  } else await api.call('text/import/apply', { view, id: plan.id })
}

export async function importFile(api: ProjectApi, view: number, how: How) {
  const path = await platform.pickFile({
    title: t('TEXT_Importer_Select_Stored_JSON'),
    filters: [{ name: 'JSON', extensions: ['json'] }],
    place: 'text-transfer',
  })
  if (path !== null) await importTexts(api, view, { kind: 'File', path }, how)
}

export async function dump(api: ProjectApi) {
  const folder = await platform.pickFolder({ title: t('TEXT_Dumper_Dialog_Select_Directory'), place: 'text-dump' })
  if (folder !== null) await api.startTask('text/dump', { folder }).done
}
