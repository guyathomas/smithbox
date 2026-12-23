import { ApiError } from '$lib/api'
import { t } from '$lib/kit'
import type { Range } from './definitions/define'

/** The nearest that the setting can be. */
export function fit(value: number, { min = -Infinity, max = Infinity, perUnit }: Range): number {
  const rounded = perUnit ? Math.round(value * perUnit) / perUnit : value
  // The settings have about seven digits: 0.1 and 0.05 are 0.15
  return Math.min(Math.max(Number(rounded.toPrecision(perUnit === 1 ? 15 : 7)), min), max)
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
