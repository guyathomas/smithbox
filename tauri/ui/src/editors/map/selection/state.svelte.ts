import type { GridKind } from '../../../bindings/ed-maptools/selection'
import { perView } from '../ui/per-view'

export type HowToSelect = 'Matching' | 'Type' | 'ModelName' | 'Layer'

/** What the tools of the selection keep. */
class Choices {
  how = $state<HowToSelect>('Matching')
  tab = $state<'mass' | 'collision'>('mass')
  /** Each is one condition. */
  inputs = $state<string[]>([''])
  /** Whether one that fits is enough. */
  any = $state(false)
  grid = $state<GridKind>('Primary')
  groups = $state.raw({ search: '', exact: false })
}
export const choicesOf = perView(() => new Choices())

export const grids = ['Primary', 'Secondary', 'Tertiary'] as const satisfies readonly GridKind[]
export const nextGrid = (grid: GridKind): GridKind => grids[(grids.indexOf(grid) + 1) % grids.length] ?? 'Primary'
