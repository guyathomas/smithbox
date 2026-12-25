/** Images into textures and textures into files (`TextureImport.cs`, `TextureExport.cs`). */
import { ApiError, platform, type ProjectApi, type Task, type TaskOptions } from '$lib/api'
import { confirm, t } from '$lib/kit'
import type { Job } from '$lib/shell'
import type { ExportWhat, ImportReport } from '../../../bindings/ed-texture/transfer'
import type { Shared, TextureSettings } from './shared.svelte'

export const images = {
  filters: [
    {
      name: 'DDS, PNG, TGA, TIFF, BMP, JPEG, WEBP',
      extensions: ['dds', 'png', 'tga', 'tif', 'tiff', 'bmp', 'jpg', 'jpeg', 'webp'],
    },
  ],
  place: 'texture-import',
}

/** Where a transfer is made, and what keeps how it went. */
export interface Place {
  api: ProjectApi
  view: number
  shared: Shared
  settings: TextureSettings
}

/** What a task gave, and whether the user stopped it. The job keeps the error. */
export async function finish<R>(job: Job<unknown>, start: (options: TaskOptions) => Task<R>) {
  let ended = undefined as Promise<{ value?: R; cancelled: boolean }> | undefined
  await job.run((options) => {
    const task = start(options)
    ended = task.done.then(
      (value) => ({ value, cancelled: false }),
      (reason: unknown) => ({ cancelled: ApiError.from(reason).code === 'Cancelled' }),
    )
    return task
  })
  return (await ended) ?? { cancelled: false }
}

export async function importWith({ shared }: Place, start: (options: TaskOptions) => Task<ImportReport>) {
  shared.result = undefined
  const { value, cancelled } = await finish(shared.importing, start)
  if (value) shared.result = { message: value.message.split('\n')[0] ?? '', failed: value.failed }
  else if (cancelled) shared.result = { message: t('TEXVIEW_TexImport_Status_Cancelled'), failed: [] }
}

export async function replaceTexture(place: Place, texture: number) {
  const file = await platform.pickFile({ ...images, title: t('TEXVIEW_TexImport_Dialog_Replace') })
  if (!file) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/import/replace', { view, texture, file }, options))
}

export async function addTextures(place: Place, tpf: number, after: number | null) {
  const files = await platform.pickFiles({ ...images, title: t('TEXVIEW_TexImport_Dialog_Add') })
  if (!files?.length) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/import/add', { view, tpf, after, files }, options))
}

export async function replaceFromFolder(place: Place, tpf: number) {
  const folder = await platform.pickFolder({ title: t('TEXVIEW_TexImport_Dialog_Folder'), place: images.place })
  if (!folder) return
  const { api, view } = place
  await importWith(place, (options) => api.startTask('texture/import/replace-folder', { view, tpf, folder }, options))
}

export async function pickExportFolder({ settings }: Pick<Place, 'settings'>): Promise<string | null> {
  const folder = settings.values.TextureViewerToolbar_ExportTextureLocation
  const picked = await platform.pickFolder({
    title: t('TEXVIEW_TexExport_Dialog_Select_Export_Dest'),
    place: 'texture-export',
    ...(folder ? { folder } : {}),
  })
  if (picked) settings.set({ TextureViewerToolbar_ExportTextureLocation: picked })
  return picked
}

/** Asks for the folder when none is set yet. */
export async function exportTextures(place: Place, what: ExportWhat): Promise<void> {
  const { api, shared, settings } = place
  const folder = settings.values.TextureViewerToolbar_ExportTextureLocation || (await pickExportFolder(place))
  if (!folder) return
  shared.result = undefined
  const request = { what, folder, format: null }
  const { value: report } = await finish(shared.exporting, (options) =>
    api.startTask('texture/export', request, options),
  )
  if (!report) return
  if (report.exists !== null && what.kind === 'Viewed') {
    const title = t('TEXVIEW_Tools_Action_Export_Texture')
    if (await confirm({ title, text: report.exists, accept: t('TEXVIEW_Export_Overwrite'), danger: true }))
      await exportTextures(place, { ...what, overwrite: true })
    return
  }
  const { files, failed } = report
  if (!failed.length && !settings.values.TextureViewerToolbar_ExportTexture_DisplayConfirm) return
  const message =
    files.length === 1 && !failed.length
      ? t('TEXVIEW_TexExport_Log_Exported_Texture', files[0]!.split(/[\\/]/).pop()!)
      : t('TEXVIEW_Export_Done', files.length, files.length + failed.length)
  shared.result = { message, failed, folder }
}
