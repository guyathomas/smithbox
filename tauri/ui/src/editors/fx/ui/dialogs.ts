import type { FxImportInfo, FxRow } from '../../../bindings/ed-fx/ui_list'
import type { FxSide } from '../../../bindings/ed-fx/edits'

export interface Side extends FxSide {
  name: string
}

/** What is asked. `doc` is that of the row, for which the version that the view shows is taken. */
export type Asked =
  | { kind: 'duplicate'; effect: FxRow; id: number; binders: string[] }
  | { kind: 'binders'; effects: FxRow[]; ticks: Record<string, number> }
  | { kind: 'delete'; effects: FxRow[] }
  | { kind: 'change-id'; effect: FxRow; id: number }
  | { kind: 'alias'; effect: FxRow }
  | { kind: 'import'; path: string; info: FxImportInfo }
  | { kind: 'compare'; a: Side; b: Side }
  | { kind: 'compare-with'; effect: FxRow }
  | { kind: 'check' }
export type AskedOf<Kind extends Asked['kind']> = Extract<Asked, { kind: Kind }>
