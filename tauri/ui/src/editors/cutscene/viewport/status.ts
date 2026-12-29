import type { ActorState } from '../../../bindings/ed-cutscene/viewport'

export function status(state?: ActorState) {
  if (typeof state === 'string') return state
  if (state && 'Failed' in state) return state.Failed
  return state ? 'Loaded' : '-'
}

export function bones(count: number | null, state?: ActorState) {
  if (state && typeof state === 'object' && 'Loaded' in state) {
    const { mapped, nodes } = state.Loaded
    return (count ?? 0) + ' (' + mapped + '/' + nodes + ')'
  }
  return count ?? '-'
}
