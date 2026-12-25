/** What the pages of the `.bhv` files share. There is one view. */
import { resource, useProject, type Event } from '$lib/api'
import { confirm, t, type Outdated } from '$lib/kit'
import { report, settingsOf, useView } from '$lib/shell'
import type { BhvInfo, BhvRecordKind, BhvSelected, BhvUiEdit } from '../../../bindings/ed-havok/bhv_ui'

export const run = (done: Promise<unknown>) => void done.catch(report)

export const settingKeys = [
  'BehaviorEditor_Properties_Show_Hex',
  'BehaviorEditor_Transitions_Game_Order',
  'BehaviorEditor_Allow_Unmodified_Save',
  'BehaviorEditor_Allow_Automatic_Save',
] as const
/** Call it while the component is made. */
export const useSettings = () => settingsOf(settingKeys)
export type BhvSettings = ReturnType<typeof useSettings>

/** What each panel needs. Call it while the component is made. */
export function useBhv() {
  const api = useProject()
  const view = useView()

  const isMine = (event: Event) =>
    event.kind === 'view-changed' &&
    event.project === api.id &&
    event.editor === 'behavior' &&
    event.change !== 'Closed'
  const answer = resource(() => api.call('bhv/info'), {
    outdated: (event, value: BhvInfo | undefined) =>
      isMine(event) ||
      event.kind === 'locale-changed' ||
      (event.kind === 'files-changed' && event.project === api.id) ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.includes(value?.file?.doc ?? -1)),
  })

  /** For every list but that of the files. */
  function outdated(event: Event, docs: number[]): Outdated | undefined {
    if (event.kind === 'locale-changed' || event.kind === 'settings-changed') return 'list'
    if (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => docs.includes(doc))) {
      return 'list'
    }
    return isMine(event) ? 'list' : undefined
  }

  const edit = (edit: BhvUiEdit) => run(api.call('bhv/edit', edit))
  const select = (object: number) => run(api.call('bhv/select', object))

  async function askAndRemove(object: number) {
    const question = await api.call('bhv/delete/question', object)
    if (question) {
      const text = `${question.message}\n\n${t('BHV_Delete_Unknown_Refs')}`
      const accept = t('BHV_Delete_Confirm')
      const cancel = t('BHV_Delete_Cancel')
      if (!(await confirm({ title: t('BHV_Delete_Title'), text, accept, cancel, danger: true }))) return
    }
    await api.call('bhv/edit', { kind: 'Delete', object })
  }
  const remove = (object: number) => run(askAndRemove(object))

  return { api, view, answer, isMine, outdated, edit, select, remove }
}
export type Bhv = ReturnType<typeof useBhv>

/** The kinds that can be copied and deleted. */
const CHANGEABLE = ['State', 'Transition', 'Condition', 'Animation'] as const
export function changeable(target: BhvSelected | null | undefined): BhvSelected | undefined {
  return target && CHANGEABLE.some((kind) => kind === target.place.kind) ? target : undefined
}

/** What the widget `bhv/hex` gets: raw data, two digits for each byte, and where its known fields are. */
export interface HexData {
  object: number
  record: BhvRecordKind
  bytes: string
  fields: { offset: number; size: number; label: string; type: string }[]
}
