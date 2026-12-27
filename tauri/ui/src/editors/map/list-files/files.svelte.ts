import { ApiError, resource, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import type { MapListFileKind } from '../../../bindings/ed-maptools/list_files'
import { isOf } from '../ui/shared.svelte'
import { perView } from '../ui/per-view'

/** What the tools keep. */
class Choices {
  tab = $state<MapListFileKind>()
  loadList = $state.raw({ path: '', search: '', exact: false, hideBlank: true })
  /** What the lists of files are searched for. */
  search = $state<Partial<Record<MapListFileKind, string>>>({})
  entries = $state.raw({ search: '', exact: false })
}
export const choicesOf = perView(() => new Choices())

/** Reads the files of a kind that aren't open yet, or one of them. */
export const openFiles = (api: ProjectApi, kind: MapListFileKind, path: string | null = null) =>
  api.startTask('map/list-files/open', { kind, path }).done

/** Something about the files of a view, which are read first. */
export const ofFiles = <T>(api: ProjectApi, view: () => number, load: () => Promise<T>) =>
  resource(load, {
    outdated: (event) => isOf(event, api.id, view()) || (event.kind === 'doc-changed' && event.project === api.id),
  })

/** A number without a fraction, from 0 to `max` or any. */
export function whole(text: string, max?: number): number {
  const value = Number(text.trim())
  const isFine = text.trim() !== '' && Number.isInteger(value) && Math.abs(value) < 2 ** 31
  if (!isFine || (max !== undefined && (value < 0 || value > max))) {
    const message = max === undefined ? t('MAPLST_Not_Whole') : t('MAPLST_Not_In_Range', max)
    throw new ApiError({ code: 'Invalid', message, details: null })
  }
  return value
}
