import type { ProjectApi } from '$lib/api'
import type { WorldCell, Layer, TileInfo } from '../../../bindings/ed-maptools/world'
import { colored } from './geometry'

type Entry = {
  image?: ImageBitmap
  pixels?: Uint8Array
  colors?: Uint8ClampedArray
  colored?: HTMLCanvasElement
  error?: string
}

const planeKey = (tile: TileInfo, layer: Layer) => [tile.doc, tile.version, layer].join('/')
type Load = () => Promise<Entry>

/** Work is requested again for every frame. Drop unstarted requests for tiles
 * that left the screen, and only keep decoded images up to the memory budget. */
export class Cache {
  #pending = new Map<string, Load>()
  #running = new Set<string>()
  #entries = new Map<string, Entry>()
  #frame = 0
  #disposed = false
  #visible = new Set<string>()
  #errors: string[] = []
  constructor(
    private api: ProjectApi,
    private redraw: () => void,
  ) {}

  begin() {
    this.#pending.clear()
    this.#visible.clear()
    this.#errors = []
  }

  #get(key: string, load: Load) {
    this.#visible.add(key)
    const entry = this.#entries.get(key)
    if (entry) {
      this.#entries.delete(key)
      this.#entries.set(key, entry)
      if (entry.error) this.#errors.push(entry.error)
    } else if (!this.#running.has(key)) this.#pending.set(key, load)
    return entry
  }

  image(cell: WorldCell, request = true) {
    const key = [cell.map, cell.level, cell.x, cell.y].join('/')
    if (!request && !this.#entries.has(key)) return
    return this.#get(key, async () => {
      const data = await this.api.startTask('map/world/image', cell).done
      const head = new DataView(data)
      const width = head.getUint32(0, true)
      const height = head.getUint32(4, true)
      const pixels = new Uint8ClampedArray(data, 8, width * height * 4)
      const image = await createImageBitmap(new ImageData(pixels, width, height))
      return { image }
    })?.image
  }

  plane(tile: TileInfo, layer: Layer, colors: Uint8ClampedArray) {
    const key = planeKey(tile, layer)
    const entry = this.#get(key, async () => {
      const data = await this.api.startTask('map/world/plane', { doc: tile.doc, version: tile.version, layer }).done
      return { pixels: new Uint8Array(data) }
    })
    if (!entry?.pixels) return
    if (entry.colors !== colors) {
      entry.colored = colored(entry.pixels, colors)
      entry.colors = colors
    }
    return entry.colored
  }

  pick(tile: TileInfo, layer: Layer, x: number, y: number) {
    return this.#entries.get(planeKey(tile, layer))?.pixels?.[y * 256 + x]
  }

  #pump() {
    while (!this.#disposed && this.#running.size < 3 && this.#pending.size) {
      const [key, load] = this.#pending.entries().next().value!
      this.#running.add(key)
      this.#pending.delete(key)
      void load()
        .catch((e: unknown): Entry => ({ error: key + ' · ' + (e instanceof Error ? e.message : String(e)) }))
        .then((entry) => {
          this.#running.delete(key)
          if (this.#disposed) {
            entry.image?.close()
            return
          }
          this.#entries.set(key, entry)
          if (!this.#frame)
            this.#frame = requestAnimationFrame(() => {
              this.#frame = 0
              this.redraw()
            })
          this.#pump()
        })
    }
  }

  end() {
    // Do not evict an entry that is still needed by the current canvas.
    for (const key of this.#entries.keys()) {
      if (this.#entries.size <= 320) break
      if (!this.#visible.has(key)) {
        this.#entries.get(key)?.image?.close()
        this.#entries.delete(key)
      }
    }
    this.#pump()
    return { pending: this.#running.size + this.#pending.size, error: this.#errors[0] }
  }

  retry() {
    for (const [key, entry] of this.#entries) if (entry.error) this.#entries.delete(key)
    this.redraw()
  }

  close() {
    this.#disposed = true
    if (this.#frame) cancelAnimationFrame(this.#frame)
    this.#pending.clear()
    for (const entry of this.#entries.values()) entry.image?.close()
    this.#entries.clear()
  }
}
