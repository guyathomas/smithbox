import { SvelteMap } from 'svelte/reactivity'
import { ApiError, type ProjectApi } from '$lib/api'
import type { WorldMapImage } from '../../../bindings/ed-maptools/world_map'
import type { Box, Camera } from './geometry'

/** The pixels of a square in each direction. */
const PIXELS = 256
const AT_ONCE = 4
const KEPT = 500

interface Square {
  picture?: ImageBitmap
  /** The last drawing that had it. */
  used: number
  state: 'waiting' | 'loading' | 'there' | 'failed'
}

/**
 * The game's images of the world map, square by square. While one is loading, the best that is there is shown in its place, so
 * that nothing flashes when the zoom goes to another level.
 */
export class Squares {
  /** Goes up when there is more to draw. */
  version = $state(0)
  /** Of the square that failed last. */
  error = $state.raw<ApiError>()
  readonly #api: ProjectApi
  readonly #squares = new Map<string, Square>()
  readonly #cells = new Map<string, Set<string>>()
  #drawing = 0
  #loading = 0
  #waiting: string[] = []
  #isOver = false

  constructor(api: ProjectApi) {
    this.#api = api
  }

  draw(context: CanvasRenderingContext2D, image: WorldMapImage, camera: Camera, box: Box, ratio: number) {
    this.#drawing++
    this.#waiting = []
    const coarsest = image.levels.length - 1
    const level = Math.max(
      0,
      image.levels.findLastIndex(({ scale }) => scale >= camera.zoom * ratio),
    )
    for (let at = coarsest; at > level; at--) this.#level(context, image, at, camera, box, at === coarsest)
    if (level > 0) this.#level(context, image, level - 1, camera, box, false)
    this.#level(context, image, level, camera, box, true)
    // What is shown in full comes before what lies under it
    this.#waiting.reverse()
    this.#evict()
    this.#load()
  }

  #level(
    context: CanvasRenderingContext2D,
    image: WorldMapImage,
    level: number,
    { x: left, y: top, zoom }: Camera,
    { width, height }: Box,
    isWanted: boolean,
  ) {
    const { scale, topRow, cells } = image.levels[level]!
    const size = PIXELS / scale
    const name = `${image.image}/${level}`
    let known = this.#cells.get(name)
    if (!known) this.#cells.set(name, (known = new Set(cells.map(([x, y]) => `${x}/${y}`))))
    const index = (at: number) => Math.floor(at / zoom / size)
    for (let row = index(-top); row <= index(height - top); row++) {
      for (let column = index(-left); column <= index(width - left); column++) {
        const cell = `${column}/${topRow - row}`
        if (!known.has(cell)) continue
        const key = `${name}/${cell}`
        let square = this.#squares.get(key)
        if (!square) {
          if (!isWanted) continue
          this.#squares.set(key, (square = { used: 0, state: 'waiting' }))
        }
        square.used = this.#drawing
        if (isWanted && square.state === 'waiting') this.#waiting.push(key)
        // Between two squares there must be no line
        const [x, y] = [Math.floor(left + column * size * zoom), Math.floor(top + row * size * zoom)]
        const [right, bottom] = [Math.ceil(left + (column + 1) * size * zoom), Math.ceil(top + (row + 1) * size * zoom)]
        if (square.picture) context.drawImage(square.picture, x, y, right - x, bottom - y)
      }
    }
  }

  #load() {
    while (this.#loading < AT_ONCE && this.#waiting.length) void this.#read(this.#waiting.shift()!)
  }

  async #read(key: string) {
    const square = this.#squares.get(key)
    if (!square || square.state !== 'waiting') return
    square.state = 'loading'
    this.#loading++
    const [image, level, x, y] = key.split('/') as [string, string, string, string]
    try {
      const args = { image, level: Number(level), x: Number(x), y: Number(y) }
      const bytes = await this.#api.startTask('map/world-map/picture', args).done
      const head = new DataView(bytes)
      const [width, height] = [head.getUint32(0, true), head.getUint32(4, true)]
      const pixels = new Uint8ClampedArray(bytes, 8, width * height * 4)
      square.picture = await createImageBitmap(new ImageData(pixels, width, height))
      square.state = 'there'
      if (this.#isOver) square.picture.close()
    } catch (reason) {
      // Not again and again
      square.state = 'failed'
      this.error = ApiError.from(reason)
    }
    this.#loading--
    if (this.#isOver) return
    this.version++
    this.#load()
  }

  #evict() {
    if (this.#squares.size <= KEPT) return
    const old = [...this.#squares].filter(([, { used, state }]) => used < this.#drawing && state !== 'loading')
    old.sort(([, a], [, b]) => a.used - b.used)
    for (const [key, square] of old.slice(0, this.#squares.size - KEPT)) {
      square.picture?.close()
      this.#squares.delete(key)
    }
  }

  close() {
    this.#isOver = true
    this.#waiting = []
    for (const square of this.#squares.values()) square.picture?.close()
    this.#squares.clear()
  }
}

/** Images of the tiles of map information in the colours of their rows. */
export class InfoPictures {
  /** The values of a layer, by the stamp of the tile. */
  readonly #values = new SvelteMap<string, Uint8Array>()
  readonly #reading = new Set<string>()
  /** By the name of the tile, with what it was made of. */
  readonly #pictures = new Map<string, { of: string; picture: OffscreenCanvas }>()
  readonly #api: ProjectApi
  constructor(api: ProjectApi) {
    this.#api = api
  }

  /** Reads what isn't there yet. */
  async read(stamps: number[], layer: string) {
    const wanted = stamps.filter((stamp) => {
      const key = `${stamp}/${layer}`
      return !this.#values.has(key) && !this.#reading.has(key)
    })
    await Promise.all(
      wanted.map(async (stamp) => {
        const key = `${stamp}/${layer}`
        this.#reading.add(key)
        try {
          const args = { stamp, layer: layer as 'Weather' }
          this.#values.set(key, new Uint8Array(await this.#api.startTask('map/map-info/pixels', args).done))
        } catch {
          // Changed meanwhile, or without this layer: then there is nothing to show
          this.#values.set(key, new Uint8Array())
        } finally {
          this.#reading.delete(key)
        }
      }),
    )
    // Those of the last steps stay for undo
    for (const key of [...this.#values.keys()].slice(0, Math.max(0, this.#values.size - 400))) this.#values.delete(key)
  }

  /** Undefined while the first is read. Later the last one is shown until then. */
  get(name: string, stamp: number, layer: string, colors: Uint32Array, look: string): OffscreenCanvas | undefined {
    const known = this.#pictures.get(name)
    const values = this.#values.get(`${stamp}/${layer}`)
    const of = `${stamp}/${layer}/${look}`
    if (!values || known?.of === of) return known?.of.includes(`/${layer}/`) ? known.picture : undefined
    if (!values.length) return
    const picture = known?.picture ?? new OffscreenCanvas(PIXELS, PIXELS)
    const image = new ImageData(PIXELS, PIXELS)
    const pixels = new Uint32Array(image.data.buffer)
    for (let i = 0; i < pixels.length; i++) pixels[i] = colors[values[i]!]!
    picture.getContext('2d')?.putImageData(image, 0, 0)
    this.#pictures.set(name, { of, picture })
    return picture
  }
}

/** A colour for each value: magenta for one without a row. The bytes are red, green, blue and alpha. */
export function colorsOf(
  palette: readonly { id: number; color: readonly [number, number, number] }[],
  { opacity, selected, none }: { opacity: number; selected: number | undefined; none: number },
): Uint32Array {
  const alpha = Math.max(0, Math.min(Math.trunc(opacity * 255), 255))
  const faded = Math.trunc(alpha / 5)
  const colors = new Uint8ClampedArray(256 * 4)
  const set = (id: number, [red, green, blue]: readonly number[], alpha: number) =>
    colors.set([red!, green!, blue!, alpha], id * 4)
  const strength = (id: number) => (selected === undefined || selected === id ? alpha : faded)
  for (let id = 0; id < 256; id++) set(id, [255, 0, 255], strength(id))
  for (const { id, color } of palette) set(id, color, strength(id))
  // Else it couldn't be seen where it is
  set(none, [255, 255, 255], selected === none ? alpha : 0)
  return new Uint32Array(colors.buffer)
}
