/** The theme and the UI scale for the canvas, which knows neither variables nor rem. */
let changes = $state(0)
// setTheme() and setLook() of the kit set both on the root element
new MutationObserver(() => changes++).observe(document.documentElement, { attributeFilter: ['style', 'class'] })

export interface Look {
  /** Pixels in a rem. */
  rem: number
  font: string
  /** For the ruler. */
  small: string
  /** A colour of CSS, also `var(--name)`, as the canvas takes it. */
  color(css: string): string
  /** The same, much paler. */
  dull(css: string): string
  /** For text on this colour: that of the theme, or black or white where it couldn't be read. */
  textOn(css: string): string
}

/** Read again when the theme or the UI scale changes. `probe` is an element that nobody sees. */
export function lookOf(probe: HTMLElement): Look {
  void changes
  const style = getComputedStyle(probe)
  const colors = new Map<string, string>()
  const dulls = new Map<string, string>()
  const texts = new Map<string, string>()
  const color = (css: string) => {
    let found = colors.get(css)
    if (found === undefined) {
      probe.style.color = ''
      probe.style.color = css
      found = style.color
      probe.style.color = ''
      colors.set(css, found)
    }
    return found
  }
  return {
    rem: parseFloat(getComputedStyle(document.documentElement).fontSize) || 14,
    font: `${style.fontSize} ${style.fontFamily}`,
    small: `${parseFloat(style.fontSize) * 0.92}px ${style.fontFamily}`,
    color,
    dull(css) {
      let found = dulls.get(css)
      if (found === undefined) {
        found = paler(color(css), color('var(--ImGui_ChildBg)'))
        dulls.set(css, found)
      }
      return found
    },
    textOn(css) {
      let found = texts.get(css)
      if (found === undefined) {
        found = readable(color('var(--kit-text)'), color(css), color('var(--ImGui_ChildBg)'))
        texts.set(css, found)
      }
      return found
    },
  }
}

let pixel: CanvasRenderingContext2D | null | undefined
/** What is seen when these are painted over each other. */
function bytes(...colors: string[]): [number, number, number] {
  pixel ??= new OffscreenCanvas(1, 1).getContext('2d', {
    willReadFrequently: true,
  }) as unknown as CanvasRenderingContext2D
  for (const color of colors) {
    pixel.fillStyle = color
    pixel.fillRect(0, 0, 1, 1)
  }
  const [r, g, b] = pixel.getImageData(0, 0, 1, 1).data
  return [r!, g!, b!]
}

/** As `GetEventColor` of the C# program: mostly grey, with a hint of the colour left. It goes darker, this to the background. */
function paler(color: string, background: string): string {
  const own = bytes(background, color)
  const back = bytes(background)
  const grey = (own[0] + own[1] + own[2]) / 3
  const part = (at: 0 | 1 | 2) => Math.round((own[at] * 0.25 + grey * 0.75) * 0.55 + back[at] * 0.45)
  return `rgb(${part(0)} ${part(1)} ${part(2)})`
}

/** The colours by type are fixed and dark, which the C# program shows with dark text in a light theme. */
function readable(text: string, color: string, background: string): string {
  const light = ([r, g, b]: [number, number, number]) => 0.299 * r + 0.587 * g + 0.114 * b
  const under = light(bytes(background, color))
  if (Math.abs(light(bytes(background, text)) - under) >= 90) return text
  return under < 128 ? 'white' : 'black'
}
