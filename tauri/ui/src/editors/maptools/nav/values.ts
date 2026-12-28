/** Empty or "-" marks this pair unreachable. Reject partial, hex and infinite values. */
export function parseCost(text: string) {
  const t = text.trim()
  if (!t || t === '-') return null
  const metres = Math.fround(Number(t))
  if (!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(t) || !Number.isFinite(metres) || metres < 0) return undefined
  return metres
}

/** A face shape has its own initial contour tolerance. Keep a tolerance chosen by hand. */
export function changeShape(before: { triangular: boolean; contourError: number }, triangular: boolean) {
  const original = before.triangular ? 0.4 : 0.15
  const contourError =
    Math.fround(before.contourError) === Math.fround(original) ? (triangular ? 0.4 : 0.15) : before.contourError
  return { triangular, contourError }
}
