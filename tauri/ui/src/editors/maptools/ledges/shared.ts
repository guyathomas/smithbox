import type { Action, Stamp } from '../../../bindings/ed-maptools/ledges'

export { checked, hint, l, label, type Point } from '$lib/edges/shared'
export type Edit = (action: Action, stamp?: Stamp) => Promise<void>
