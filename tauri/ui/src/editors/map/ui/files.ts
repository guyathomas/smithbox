/** What is done with whole maps. */
import type { ProjectApi } from '$lib/api'
import { choose, confirm, t } from '$lib/kit'
import { saveWith } from '$lib/shell'
import type { SaveError, Unloaded, UnsavedAnswer } from '../../../bindings/ed-map/session'
import { sharedOf } from './shared.svelte'

/** Runs a command that asks first when something isn't saved. False: the user left it. */
export async function withAnswer(ask: (answer: UnsavedAnswer | null) => Promise<Unloaded>): Promise<boolean> {
  const asked = await ask(null)
  if (asked.kind === 'Done') return true
  const { title, text, unsaved } = asked
  if (!unsaved.length) {
    if (!(await confirm({ title, text }))) return false
    await ask('Discard')
    return true
  }
  const answer = await choose({
    title,
    text,
    choices: [
      { id: 'Save', label: t('INTERFACE_Message_Box_Yes') },
      { id: 'Discard', label: t('INTERFACE_Message_Box_No') },
    ],
  })
  if (!answer) return false
  await ask(answer)
  return true
}

export const unloadMaps = (api: ProjectApi, maps: string[]) =>
  withAnswer((answer) => api.startTask('map/unload', { maps, answer }).done)

export const unloadAll = (api: ProjectApi, view: number) =>
  withAnswer((answer) => api.startTask('map/unload-all', { view, answer }).done)

export const saveMaps = (api: ProjectApi, maps: string[]) =>
  saveWith(api.id, () => api.startTask('map/save', { maps }).done)

/** A save failed because a name means nothing (`HandleSaveException`): it can be cleared, or the user goes to it. */
export async function askAboutMissing(api: ProjectApi, view: number, { message, missing }: SaveError) {
  if (!missing) return
  const { object, fields, name } = missing
  const select = () => sharedOf(api.id).select(api, view, object)
  const [shown] = await api.call('map/entities/info', { objects: [object] })
  if (!shown) return
  const title = t('MAP_SaveException_Error_Log_Title')
  if (!fields.length) {
    // The model of a part can't be empty
    if (await confirm({ title, text: t('MAP_SaveException_Error_Log', message) })) await select()
    return
  }
  const answer = await choose({
    title,
    text: t('MAP_SaveException_Missing_Reference', shown.shownName, fields.join(', '), name),
    choices: [
      { id: 'clear', label: t('INTERFACE_Message_Box_Yes') },
      { id: 'select', label: t('INTERFACE_Message_Box_No') },
    ],
  })
  if (answer === 'select') await select()
  else if (answer === 'clear') {
    await api.call('map/field/clear-references', { fields: fields.map((path) => ({ object, path })) })
  }
}
