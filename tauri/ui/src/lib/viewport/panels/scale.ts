/** How long the bar is at most, in pixels of the page. */
const MOST = 150

export interface Scale {
  /** In pixels of the page. */
  width: number
  text: string
}

/**
 * The longest bar of 1, 2 or 5 times a power of ten metres that fits. In a flat view a metre is the same everywhere.
 * C#: `DrawScaleBar`.
 *
 * @param projection The camera of the picture, in columns
 * @param height The height of the picture on the page
 */
export function scaleOf(projection: ArrayLike<number>, height: number): Scale | undefined {
  // The view is 2 high in the end
  const pixels = (Math.abs(projection[5]!) * height) / 2
  if (!(pixels > 0) || !Number.isFinite(pixels)) return
  const most = MOST / pixels
  const power = 10 ** Math.floor(Math.log10(most))
  const metres = Math.max(...[1, 2, 5, 10].map((step) => step * power).filter((length) => length <= most * 1.000001))
  return { width: metres * pixels, text: nameOf(metres) }
}

function nameOf(metres: number): string {
  const [value, unit] = metres >= 1000 ? [metres / 1000, 'km'] : metres >= 1 ? [metres, 'm'] : [metres * 100, 'cm']
  return `${Number(value.toFixed(2))} ${unit}`
}
