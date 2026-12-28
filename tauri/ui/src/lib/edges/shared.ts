import { t } from '$lib/kit'
import type { Row } from '../../bindings/ed-maptools/ledges'

export type Point = Row['a']
export const l = (name: string, ...args: unknown[]) => t('MAP_EdgeEditor_' + name, ...args)
export const hint = (name: string, ...args: unknown[]) => t('MAP_Ledges_' + name, ...args)
export const label = (i: number, row: Row) =>
  row.kind === 'Grapple'
    ? l('Entry_Grapple', i, row.variation)
    : l('Entry_Segment', i, l('Type_' + row.kind), row.group, row.variation)

export function checked(text: string, range?: [number, number]) {
  const value = Number(text)
  if (
    !text.trim() ||
    !Number.isFinite(Math.fround(value)) ||
    (range && (!Number.isInteger(value) || value < range[0] || value > range[1]))
  )
    throw new Error(hint('Invalid'))
  return value
}
