/** Exports and imports, with the questions that they have. */
import { callApp, platform, type ProjectApi } from '$lib/api'
import { choose, confirm, t } from '$lib/kit'
import type { AskedImport, Exported } from '../../../bindings/ed-tae/ui'

/** Null when the user chose none. */
export async function chooseExportFolder(): Promise<string | null> {
  const title = t('TAE_SelectionWindow_Dialog_Select_Export_Folder')
  const folder = await platform.pickFolder({ title, place: 'tae-export' })
  if (folder) await callApp('settings/set', { values: { TimeActEditor_Export_Directory: folder } })
  return folder
}

const ask = (text: string, danger = true) =>
  confirm({
    title: t('SYS_Warning_Header'),
    text,
    accept: t('INTERFACE_Message_Box_Yes'),
    cancel: t('INTERFACE_Message_Box_No'),
    danger,
  })

async function exportWith(start: (overwrite: boolean) => Promise<Exported>, question: (of: Exists) => string) {
  let overwrite = false
  for (;;) {
    const done = await start(overwrite)
    if (done.kind === 'Done') return
    if (done.kind === 'NoFolder') {
      if (!(await chooseExportFolder())) return
    } else {
      if (!(await ask(question(done)))) return
      overwrite = true
    }
  }
}
type Exists = Extract<Exported, { kind: 'Exists' }>

export const exportTimeAct = (api: ProjectApi, timeAct: number) =>
  exportWith(
    (overwrite) => api.startTask('tae/time-act/export', { timeAct, overwrite }).done,
    ({ path }) => t('TAE_SelectionWindow_Dialog_Overwrite_File', path),
  )

/** Without an animation all that the filter leaves. */
export const exportAnimations = (
  api: ProjectApi,
  view: number,
  animation: number | null,
  { text, exact }: { text: string; exact: boolean },
) =>
  exportWith(
    (overwrite) => api.startTask('tae/animation/export', { view, animation, filter: text, exact, overwrite }).done,
    ({ count, path }) =>
      animation === null
        ? t('TAE_AnimationWindow_Dialog_Overwrite_Files', count, path)
        : t('TAE_SelectionWindow_Dialog_Overwrite_File', path),
  )

export async function importTimeAct(api: ProjectApi, view: number, timeAct: number) {
  const title = t('TAE_SelectionWindow_Dialog_Select_Import_File')
  const path = await platform.pickFile({ title, filters: [{ name: 'TAE', extensions: ['tae'] }], place: 'tae-import' })
  if (!path) return
  const start = (existing: 'Replace' | 'Keep' | null) =>
    api.startTask('tae/time-act/import', { view, timeAct, path, existing }).done
  const asked = await start(null)
  if (!asked) return
  const answer = await choose({
    title: t('SYS_Warning_Header'),
    text: t('TAE_SelectionWindow_Dialog_Import_Replace', asked.replaces),
    choices: [
      { id: 'Replace', label: t('INTERFACE_Message_Box_Yes') },
      { id: 'Keep', label: t('INTERFACE_Message_Box_No') },
    ],
  })
  if (answer) await start(answer)
}

export async function importAnimation(
  api: ProjectApi,
  view: number,
  animation: number,
  name: string,
  sourceName: string,
) {
  const title = t('TAE_AnimationWindow_Dialog_Select_Import_File')
  const filters = [{ name: 'HKX', extensions: ['hkx'] }]
  const path = await platform.pickFile({ title, filters, place: 'tae-import-hkx' })
  if (!path) return
  const confirmed: AskedImport[] = []
  for (;;) {
    const asked = await api.startTask('tae/animation/import', { view, animation, path, confirmed }).done
    if (!asked) return
    const text =
      asked === 'Replace'
        ? t('TAE_AnimationWindow_Dialog_Import_Replace', name)
        : t('TAE_AnimationWindow_Dialog_Import_Other_Types', path, sourceName)
    if (!(await ask(text))) return
    confirmed.push(asked)
  }
}
