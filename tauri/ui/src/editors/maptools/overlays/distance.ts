type Point = [number, number, number]
export const metres = (value: number, decimals = 3) => String(Number(value.toFixed(decimals)))
export function measure(a?: Point | null, b?: Point | null) {
  if (!a || !b) return
  const dx = b[0] - a[0],
    dy = b[1] - a[1],
    dz = b[2] - a[2]
  return {
    distance: metres(Math.hypot(dx, dy, dz)),
    horizontal: metres(Math.hypot(dx, dz)),
    vertical: metres(dy),
    delta: [dx, dy, dz].map((v) => metres(v)),
  }
}
