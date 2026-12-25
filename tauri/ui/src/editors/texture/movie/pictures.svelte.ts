/** The images of movies as the stage draws them. One that changes is shown as it was until the new one is there. */
import { SvelteMap } from 'svelte/reactivity'
import { ApiError, type ProjectApi } from '$lib/api'

interface Entry {
  version: string
  /** Undefined while it is read for the first time, and null when there is none. */
  bitmap: HTMLCanvasElement | null | undefined
  /** In other colors, by them. */
  tinted: Map<string, HTMLCanvasElement>
}

/** How many are asked for at once. */
const AT_ONCE = 4
/** Animations of colors would make ever more. */
const MOST_TINTS = 16

export class MovieImages {
  readonly #entries = new SvelteMap<string, Entry>()
  #waiting: { name: string; version: string }[] = []
  #running = 0
  readonly #asked = new Map<string, string>()

  /** The image for a name, which is asked for if it isn't known for this version. Another call says when it is there. */
  get(api: ProjectApi, version: string, name: string): HTMLCanvasElement | null | undefined {
    const key = name.toLowerCase()
    const known = this.#entries.get(key)
    if (known?.version !== version && this.#asked.get(key) !== version) {
      this.#asked.set(key, version)
      this.#waiting = this.#waiting.filter((other) => other.name.toLowerCase() !== key)
      this.#waiting.push({ name, version })
      // Not in the effect that draws, which would depend on what a call reads
      queueMicrotask(() => this.#next(api))
    }
    return known?.bitmap
  }

  /** The same, multiplied with a color. */
  tinted(api: ProjectApi, version: string, name: string, color: readonly number[]) {
    const image = this.get(api, version, name)
    if (!image || color.every((part) => part === 1)) return image
    const { tinted } = this.#entries.get(name.toLowerCase())!
    const key = color.join()
    const known = tinted.get(key)
    if (known) return known
    const made = canvasOf(image.width, image.height)
    const context = made.getContext('2d')!
    context.drawImage(image, 0, 0)
    context.globalCompositeOperation = 'multiply'
    context.fillStyle = `rgb(${color.map((part) => part * 255).join(' ')})`
    context.fillRect(0, 0, image.width, image.height)
    // What was transparent has the color now
    context.globalCompositeOperation = 'destination-in'
    context.drawImage(image, 0, 0)
    if (tinted.size >= MOST_TINTS) tinted.delete(tinted.keys().next().value!)
    tinted.set(key, made)
    return made
  }

  #next(api: ProjectApi) {
    while (this.#running < AT_ONCE) {
      const next = this.#waiting.shift()
      if (!next) return
      this.#running++
      void this.#read(api, next).finally(() => {
        this.#running--
        this.#next(api)
      })
    }
  }

  async #read(api: ProjectApi, { name, version }: { name: string; version: string }) {
    const key = name.toLowerCase()
    let bitmap: HTMLCanvasElement | null = null
    try {
      bitmap = toCanvas(await api.startTask('texture/movie/image/pixels', { name }).done)
    } catch (reason) {
      if (ApiError.from(reason).code !== 'NotFound') console.warn(`The image ${name} can't be shown`, reason)
    }
    // Asked for again meanwhile
    if (this.#asked.get(key) !== version) return
    this.#entries.set(key, { version, bitmap, tinted: new Map() })
  }
}

function canvasOf(width: number, height: number) {
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = height
  return canvas
}

function toCanvas(bytes: ArrayBuffer): HTMLCanvasElement {
  const head = new DataView(bytes)
  const [width, height] = [head.getUint32(0, true), head.getUint32(4, true)]
  const canvas = canvasOf(width, height)
  const pixels = new ImageData(new Uint8ClampedArray(bytes, 8, width * height * 4), width, height)
  canvas.getContext('2d')!.putImageData(pixels, 0, 0)
  return canvas
}
