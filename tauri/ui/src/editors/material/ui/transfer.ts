/** Materials as JSON, by the clipboard and by files (`MatDataTransfer.cs`). */
import { platform, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import type { EntryList } from '../../../bindings/ed-material/edit'
import { refuse } from './shared.svelte'

const files = { filters: [{ name: 'JSON', extensions: ['json'] }], place: 'material-json' }

export async function copyMaterial(api: ProjectApi, file: number) {
  await platform.writeClipboard(await api.call('material/file/json', { file }))
}

export async function pasteMaterial(api: ProjectApi, view: number, file: number) {
  const text = await platform.readClipboard()
  await api.call('material/file/paste', { view, file, text: text ?? '' })
}

export async function exportMaterial(api: ProjectApi, file: number, name: string) {
  const path = await platform.pickSavePath({ ...files, title: t('MAT_Transfer_Export'), fileName: `${name}.json` })
  if (path !== null) await api.startTask('material/file/export', { file, path }).done
}

/** The new material comes after `near`. */
export async function importMaterial(api: ProjectApi, view: number, near: number) {
  const path = await platform.pickFile({ ...files, title: t('MAT_Transfer_Import') })
  if (path !== null) await api.startTask('material/file/import', { view, near, path }).done
}

/** All that differ from the game's, of a binder or, with null, of all. */
export async function exportModified(api: ProjectApi, binder: number | null) {
  if (!(await api.call('material/modified-count', { binder }))) return refuse(t('MAT_Transfer_Export_Modified_None'))
  const path = await platform.pickSavePath({ ...files, title: t('MAT_Transfer_Export_Modified') })
  if (path !== null) await api.startTask('material/export-modified', { binder, path }).done
}

export async function copyEntry(api: ProjectApi, file: number, list: EntryList, index: number) {
  await platform.writeClipboard(await api.call('material/entry/json', { file, list, index }))
}

export async function pasteEntry(
  api: ProjectApi,
  place: { view: number; file: number; list: EntryList; index: number; over: boolean },
) {
  const text = await platform.readClipboard()
  await api.call('material/entry/paste', { ...place, text: text ?? '' })
}
