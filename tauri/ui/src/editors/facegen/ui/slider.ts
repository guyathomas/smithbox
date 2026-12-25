/** What the bytes 0 and 255 are in the game. The first can be the greater one: then the slider moves as the byte does. */
export type Span = readonly [number, number]

export const valueOf = ([first, last]: Span, byte: number) => first + (last - first) * (byte / 255)

export function byteOf([first, last]: Span, value: number): number {
  if (first === last) return 0
  return Math.min(255, Math.max(0, Math.round(((value - first) / (last - first)) * 255)))
}

/** With enough decimals to tell a byte from the next one. */
export function valueText([first, last]: Span, value: number): string {
  const step = Math.abs(last - first) / 255
  return value.toFixed(step >= 0.1 ? 1 : step >= 0.01 ? 2 : 3)
}

/** The byte for what was typed: a value of the game, or without a range the byte itself. */
export function readValue(text: string, range: Span | null): number | undefined {
  const value = Number(text.trim().replace(',', '.'))
  if (!text.trim() || !Number.isFinite(value)) return undefined
  return range ? byteOf(range, value) : Math.min(255, Math.max(0, Math.round(value)))
}
