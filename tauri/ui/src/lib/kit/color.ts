/** The parts are from 0 to 1. A light may have more than 1. */
export interface Color {
  r: number
  g: number
  b: number
  a: number
}

/** Hue from 0 to 360, the others from 0 to 1. */
export interface Hsv {
  h: number
  s: number
  v: number
}

export function toHsv({ r, g, b }: Color): Hsv {
  const v = Math.max(r, g, b)
  const span = v - Math.min(r, g, b)
  if (span <= 0) return { h: 0, s: 0, v }
  const h = v === r ? (g - b) / span : v === g ? 2 + (b - r) / span : 4 + (r - g) / span
  return { h: (h * 60 + 360) % 360, s: span / v, v }
}

export function fromHsv({ h, s, v }: Hsv, a: number): Color {
  const part = (n: number) => {
    const k = (n + h / 60) % 6
    return v - v * s * Math.max(0, Math.min(k, 4 - k, 1))
  }
  return { r: part(5), g: part(3), b: part(1), a }
}

const byte = (part: number) =>
  Math.round(Math.max(0, Math.min(part, 1)) * 255)
    .toString(16)
    .padStart(2, '0')

export const toHex = ({ r, g, b, a }: Color, alpha: boolean) =>
  `#${byte(r)}${byte(g)}${byte(b)}${alpha ? byte(a) : ''}`.toUpperCase()

/** `#RGB`, `#RRGGBB` or `#RRGGBBAA`, with or without the sign. */
export function fromHex(text: string, a: number): Color | undefined {
  let hex = text.trim().replace(/^#/, '')
  if (/^[0-9a-f]{3}$/i.test(hex)) hex = hex.replace(/./g, '$&$&')
  if (!/^([0-9a-f]{6}|[0-9a-f]{8})$/i.test(hex)) return undefined
  const part = (at: number) => parseInt(hex.slice(at, at + 2), 16) / 255
  return { r: part(0), g: part(2), b: part(4), a: hex.length === 8 ? part(6) : a }
}

export const toCss = ({ r, g, b, a }: Color) => `rgb(${r * 100}% ${g * 100}% ${b * 100}% / ${a})`
