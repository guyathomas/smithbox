/** What the Layout panel, its menu and the import do with cells. */
import { platform } from '$lib/api'
import { t } from '$lib/kit'
import { pickExportFolder, finish, images, importWith, type Place } from '../ui/transfer'

export async function replaceCells(place: Place) {
  const path = await platform.pickFile({ ...images, title: t('TEXVIEW_TexImport_Dialog_Replace_Cell') })
  if (!path) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/layout/replace', { view, path }, options))
}

export async function replaceCellsFromFolder(place: Place) {
  const title = t('TEXVIEW_TexImport_Dialog_Cells_Folder')
  const path = await platform.pickFolder({ title, place: images.place })
  if (!path) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/layout/replace-folder', { view, path }, options))
}

export async function insertCells(place: Place) {
  const files = await platform.pickFiles({ ...images, title: t('TEXVIEW_TexImport_Dialog_Insert_Cells') })
  if (!files?.length) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/layout/insert', { view, files }, options))
}

export async function copyToLow(place: Place, cells: number[]) {
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/layout/copy-to-low', { view, cells }, options))
}

/** Asks for the folder when none is set yet. */
export async function exportCells(place: Place) {
  const { api, view, shared, settings } = place
  const folder = settings.values.TextureViewerToolbar_ExportTextureLocation || (await pickExportFolder(place))
  if (!folder) return
  shared.result = undefined
  const { value: message } = await finish(shared.exporting, (options) =>
    api.startTask('texture/layout/export', { view }, options),
  )
  if (message) shared.result = { message, failed: [], folder }
}

export async function addNext({ api, view, shared }: Place) {
  const added = await api.call('texture/layout/add-next', { view })
  shared.result = added ? undefined : { message: t('TEXVIEW_Layout_Status_No_Slot'), failed: [] }
}
