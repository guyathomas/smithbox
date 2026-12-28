import { callApp, resource, type Event, type HistoryId } from '$lib/api'
import type { Outdated } from '$lib/kit'
import { report } from '$lib/shell'
import type { Settings } from '../../../bindings/sb-settings/settings'

/** Every view of the Param Editor writes into this one. */
export const history: HistoryId = { editor: 'param', view: 0 }

const isOf = (event: Event, project: number, view: number) =>
  event.kind === 'view-changed' &&
  event.project === project &&
  event.editor === 'param' &&
  event.view === view &&
  event.change !== 'Closed'

/** What the panels show beside their lists. */
export const panelOutdated =
  (project: number, view: () => number) =>
  (event: Event, value: { docs: number[]; search?: string } | undefined): boolean =>
    isOf(event, project, view()) ||
    event.kind === 'settings-changed' ||
    event.kind === 'locale-changed' ||
    (event.kind === 'doc-changed' &&
      event.project === project &&
      (!value || readsOtherParams(value.search) || event.docs.some((doc) => value.docs.includes(doc))))

// These searches can read rows from outside the documents shown in the current panel.
// A saved filter can contain its own joins and references, so its dependencies are dynamic.
function readsOtherParams(search?: string): boolean {
  return !!search && /(?:^|&&)\s*!?(?:semijoin|propref|modifiedfilter)(?:\s|&&|$)/.test(search)
}

// A semijoin runs another row search with the same selection, even several joins deep.
// A name or pattern containing "selected" in an ordinary filter doesn't depend on selection.
function usesSelection(search: string): boolean {
  return search.split('&&').some((part) => {
    const term = part.trim()
    return /^!?selected(?:\s|$)/.test(term) || (/^!?semijoin /.test(term) && /\s!?selected(?:\s|$)/.test(term))
  })
}

/**
 * The lists get their search and param as arguments. So another filter of the view, such as the search for fields, doesn't
 * make them anew and scroll them.
 */
export const listOutdated =
  (project: number, view: () => number, search?: () => string) =>
  (event: Event, docs: number[]): Outdated | undefined => {
    if (isOf(event, project, view())) {
      // Both selected and !selected can replace the entire result without changing its size.
      if (event.kind === 'view-changed' && event.change === 'Selection' && search && usesSelection(search())) {
        return 'list'
      }
      return 'rows'
    }
    if (event.kind === 'settings-changed' || event.kind === 'locale-changed') return 'list'
    // The mark of an unsaved param
    if (event.kind === 'files-changed' && event.project === project) return 'rows'
    if (event.kind !== 'doc-changed' || event.project !== project) return undefined
    if (readsOtherParams(search?.())) return 'list'
    if (!event.docs.some((doc) => docs.includes(doc))) return undefined
    return event.cause.kind === 'Live' ? 'rows' : 'list'
  }

/** Settings that follow what is set elsewhere. */
export function settingsOf<const K extends keyof Settings>(keys: readonly K[]) {
  const stored = resource<Partial<Settings>>(() => callApp('settings/get', { keys: [...keys] }), {
    outdated: (event) =>
      event.kind === 'settings-changed' && (!event.keys.length || keys.some((key) => event.keys.includes(key))),
  })
  return {
    get values(): Partial<Pick<Settings, K>> {
      return stored.value ?? {}
    },
    set: (values: Partial<Pick<Settings, K>>) => void callApp('settings/set', { values }).catch(report),
  }
}

/** A whole number as the user types it. */
export function wholeNumber(text: string): number | undefined {
  const number = Number(text.trim())
  return /^[+-]?\d+$/.test(text.trim()) && Number.isSafeInteger(number) ? number : undefined
}

/** The pinned entries that are seen without scrolling. */
export const pinnedShown = 10
/** In rem. */
export const rowHeight = 1.6

/** A single line of text with less vertical padding in compact mode. */
export const listHeight = (compact?: boolean) => (compact ? 1.3 : rowHeight)
