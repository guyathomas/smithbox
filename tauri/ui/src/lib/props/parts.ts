/** The components that editors add for `Widget::Custom` and `Decoration::Custom`. */
import type { Component } from 'svelte'
import type { Cell, HistoryId, PropertyRow, Target } from '$lib/api'

/** What a field belongs to. Fields keep the one they had when an edit began. */
export interface Place {
  target: Target
  history: HistoryId
  path: string
}

/** What such a component gets. */
export interface PartProps {
  /** From Rust, as the provider or decorator sent it. */
  data: unknown
  row: PropertyRow
  /** Of the edited column. */
  cell: Cell
  place: Place
  /** One text for each part, null to leave it as it is. A refusal fails the promise. */
  edit: (text: (string | null)[], place: Place) => Promise<unknown>
  /** Shows a value until the edit or `cancel`. */
  live: (text: (string | null)[], place: Place) => Promise<unknown>
  cancel: (place: Place) => Promise<unknown>
}

type Load = () => Promise<{ default: Component<PartProps> }>
const parts = new Map<string, () => Promise<Component<PartProps>>>()

/**
 * `defineParts({ 'fx/curve': () => import('./Curve.svelte') })`, once, where the panel is defined. The name is the one in
 * Rust; begin it with the editor.
 */
export function defineParts(added: Record<string, Load>) {
  for (const [name, load] of Object.entries(added)) {
    let loaded: Promise<Component<PartProps>> | undefined
    parts.set(name, () => {
      loaded ??= load().then(
        (module) => module.default,
        (error: unknown) => {
          // So that the next row tries again
          loaded = undefined
          throw error
        },
      )
      return loaded
    })
  }
}

export const findPart = (name: string) => parts.get(name)
