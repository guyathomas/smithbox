import { t } from './backend.svelte'
import { ApiError } from '$lib/api'

/** What a number of the program's settings may be. */
export interface Range {
  min?: number
  max?: number
  /** What one step of the grip or an arrow key adds. */
  step?: number
  /** A step is about a hundredth of the number instead, for a range that goes from very little to very much. `min` is above 0. */
  relative?: boolean
  /** How many values there are between two whole numbers. 1: only whole numbers. */
  perUnit?: number
}

/** The nearest that the setting can be. */
export function fit(value: number, { min = -Infinity, max = Infinity, perUnit }: Range): number {
  const rounded = perUnit ? Math.round(value * perUnit) / perUnit : value
  // The settings have about seven digits: 0.1 and 0.05 are 0.15
  return Math.min(Math.max(Number(rounded.toPrecision(perUnit === 1 ? 15 : 7)), min), max)
}

/** The number some steps further. */
export function move(value: number, steps: number, range: Range): number {
  if (!range.relative) return fit(value + steps * (range.step ?? 1), range)
  return steps ? fit(Number((value * 1.01 ** steps).toPrecision(3)), range) : value
}

export function parse(text: string, range: Range): number {
  // A comma is a decimal sign, and in a whole number it could only be between the thousands
  const plain = range.perUnit === 1 ? text.trim() : text.trim().replace(',', '.')
  const value = Number(plain)
  if (!plain || !Number.isFinite(value)) {
    throw new ApiError({ code: 'Invalid', message: t('PROPS_Invalid_Number', text), details: null })
  }
  return fit(value, range)
}

/** `5 – 3600`, where both ends are known. */
export const span = ({ min, max }: Range) => (min === undefined || max === undefined ? undefined : `${min} – ${max}`)
