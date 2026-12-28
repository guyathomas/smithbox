import { t } from '$lib/kit'
export const l = (key: string, ...args: unknown[]) => t('MAP_Creation_' + key, ...args)
export const m = (key: string, ...args: unknown[]) => t('MAP_MassCreate_' + key, ...args)
export const pt = (key: string, ...args: unknown[]) => t('MAP_CreateAtPoint_' + key, ...args)
export function checked(text: string, integer = false) {
  const value = Number(text)
  if (!text.trim() || !Number.isFinite(Math.fround(value))) throw new Error(l('Range'))
  if (integer && (!Number.isInteger(value) || value < 1 || value > 2147483647)) throw new Error(l('Integer'))
  return value
}
