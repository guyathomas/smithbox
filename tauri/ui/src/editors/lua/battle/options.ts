import type { Event, ProjectId } from '$lib/api'

export const actions = ['Attack', 'Guard', 'Estus', 'Roll', 'Jump'] as const
const common = [
  'FindAttack',
  'Damaged',
  'TargetIsGuard',
  'UseItem',
  'Shoot',
  'SuccessGuard',
  'GuardBreak',
  'MissSwing',
  'ParryTiming',
  'SuccessParry',
  'ReboundByOpponentGuard',
  'TargetOutOfRange',
]

export function interrupts(tested: readonly string[], selected: string) {
  return [...new Set(['', ...common, ...tested, selected])]
}

/** Goal methods and underscore-prefixed actions use the same final component in the act list. */
export function shortFunction(name: string | null) {
  if (name === null) return '?'
  const at = Math.max(name.lastIndexOf('.'), name.lastIndexOf('_'))
  return at > 0 && at < name.length - 1 ? name.slice(at + 1) : name
}

export const number = (n: number, decimals = 2) => String(Number(n.toFixed(decimals)))

export function affected(project: ProjectId, event: Event): boolean {
  if (event.kind === 'settings-changed')
    return (
      !event.keys.length ||
      event.keys.some(
        (k) =>
          k.startsWith('LuaEditor_') || k === 'TimeActEditor_Floor_Material' || k.startsWith('Viewport_Environment_'),
      )
    )
  if (event.kind === 'locale-changed') return true
  if (event.kind === 'view-changed') return event.project === project && event.editor === 'lua'
  return (event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === project
}
