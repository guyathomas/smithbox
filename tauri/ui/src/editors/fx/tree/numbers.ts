import { ApiError } from '$lib/api'
import { t } from '$lib/kit'

const wrong = (message: string) => new ApiError({ code: 'Invalid', message, details: null })

/** What was typed, as a number. In an async function a field shows why it is none. */
export function readNumber(text: string): number {
  const number = Number(text.trim().replace(',', '.') || NaN)
  if (!Number.isFinite(number)) throw wrong(t('PROPS_Invalid_Number', text))
  return number
}

export function readInteger(text: string, low = -(2 ** 31), high = 2 ** 31 - 1): number {
  const number = Number(text.trim() || NaN)
  if (!Number.isInteger(number) || number < low || number > high)
    throw wrong(t('PROPS_Invalid_Integer', text, low, high))
  return number
}

/** A value after some steps of the grip, without the noise of adding floats. */
export function stepped(value: number, steps: number, isInteger: boolean): number {
  if (isInteger) return value + steps
  const size = 10 ** Math.floor(Math.log10(Math.max(Math.abs(value), 1)) - 2)
  return Number((value + steps * size).toPrecision(7))
}
