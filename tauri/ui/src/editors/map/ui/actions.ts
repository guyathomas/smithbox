/** What the menus and the keys do to the selected objects. */
import { ApiError, type ProjectApi } from '$lib/api'
import { afterSelecting, choose, t } from '$lib/kit'
import { report } from '$lib/shell'
import type { MapOrderDirection, References } from '../../../bindings/ed-map/actions'
import { run, sharedOf } from './shared.svelte'

/** Whether references that will mean nothing are to be emptied too. Undefined: the user left it. */
export async function askToClear({ question }: References): Promise<boolean | undefined> {
  if (question === null) return false
  const answer = await choose({
    title: t('MAP_Options_Dialog_Confirm'),
    text: question,
    choices: [
      { id: 'clear', label: t('INTERFACE_Message_Box_Yes') },
      { id: 'keep', label: t('INTERFACE_Message_Box_No') },
    ],
  })
  return answer && answer === 'clear'
}

/** Whether they are gone: the user can leave the question about what refers to them. */
export async function deleteObjects(api: ProjectApi, objects: number[]): Promise<boolean> {
  if (!objects.length) return true
  const clearReferences = await askToClear(await api.call('map/object/broken-references', { objects, map: null }))
  if (clearReferences === undefined) return false
  await api.call('map/object/delete', { objects, clearReferences })
  return true
}

export function actionsOf(api: ProjectApi, view: () => number, toMap: (how: 'duplicate' | 'move') => void) {
  const shared = sharedOf(api.id)
  /** With the row that was just clicked. */
  const withSelected = (act: (objects: number[]) => Promise<unknown>) =>
    run(
      afterSelecting(async () => {
        const { objects } = await api.call('map/selection', { view: view() })
        if (objects.length) await act(objects)
      }),
    )
  async function paste(map: number | undefined) {
    if (map === undefined || !shared.clipboard.count) return
    await api.call('map/object/paste', { map, at: await shared.placement(api, view()) })
  }
  async function pasteBack() {
    const { warning } = await api.call('map/object/paste-back', { at: await shared.placement(api, view()) })
    if (warning) report(new ApiError({ code: 'Refused', message: warning, details: null }))
  }
  return {
    copy: () => withSelected(async (objects) => (shared.clipboard = await api.call('map/object/copy', { objects }))),
    paste: (map: number | undefined) => run(paste(map)),
    pasteBack: () => run(pasteBack()),
    duplicate: () =>
      withSelected((objects) => api.call('map/object/duplicate', { objects, map: null, node: null, group: false })),
    remove: () => withSelected((objects) => deleteObjects(api, objects)),
    toMap: (how: 'duplicate' | 'move') => withSelected(async () => toMap(how)),
    reorder: (direction: MapOrderDirection) =>
      withSelected((objects) => api.call('map/object/reorder', { objects, direction })),
    frame: () => run(afterSelecting(() => shared.frame(api, view()))),
    jump: () => withSelected(async () => void (shared.wanted[view()] = { object: null })),
    deselect: () => run(afterSelecting(() => api.call('map/select', { view: view(), objects: [], mode: 'Replace' }))),
  }
}
export type Actions = ReturnType<typeof actionsOf>
