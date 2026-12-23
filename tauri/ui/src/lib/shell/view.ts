import { getContext } from 'svelte'
import type { HistoryId } from '$lib/api'
import { PANEL, type PanelScope } from './define'

/** The panel a component is in. A shared panel's view is the active one, so read `view` where it is used. */
export interface PanelView extends PanelScope {
  readonly editor: string
  /** The id of the panel: `param/rows`. */
  readonly panel: string
  readonly view: number
  /** What the commands of undo and of the property grid take. */
  readonly history: HistoryId
  /** Whether it is the view that menus and links are about. */
  readonly active: boolean
  /** What the view shows, for the tabs when there are several: the name of a param or a map. */
  describe(text: string): void
  /** Closes this panel. */
  close(): void
}

/** Call it while the component is made. */
export function useView(): PanelView {
  const view = getContext<PanelView | undefined>(PANEL)
  if (!view) throw new Error('useView() needs a component inside a panel')
  return view
}
