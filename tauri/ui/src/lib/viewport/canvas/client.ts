import type { InputEvent, ViewportId } from '../../../bindings/sb-render/presenter'
import { readPicture, type Picture } from './picture'
import { openSource, type Listener, type PictureSource, type SourceOptions } from './source'

export interface ClientOptions {
  viewport: ViewportId
  /** Called for each picture, at once. */
  paint: (picture: Picture) => void
  /** There won't be any more. */
  ended?: () => void
  /** How many pictures may be on their way at the same time. */
  ahead?: number
  /** A live editor preference. Measurements without it use the display rate. */
  frameRate?: () => number | undefined
  only?: SourceOptions['only']
}

/** Tries again so often when the connection breaks, in milliseconds. */
const RETRIES = [100, 500, 2000]

/**
 * Asks for pictures and sends what the user does. Everything the user did since the last frame of the screen goes in one
 * message, and no more pictures are asked for than the screen has frames. A picture that is late doesn't cost a whole
 * frame more: the next one is then asked for as soon as it is here.
 */
export class ViewportClient {
  readonly #options: ClientOptions
  readonly #ahead: number
  readonly #page = crypto.getRandomValues(new Uint32Array(1))[0]!
  #source: PictureSource | undefined
  #size: [number, number] = [0, 0]
  #events: InputEvent[] = []
  #input = 0
  #received = 0
  #asked = 0
  /** A frame of the screen has passed since the last picture was asked for. */
  #due = true
  #interval = 0
  #nextPicture = 0
  #changed = false
  #frame: number | undefined
  #retries = 0
  /** It has shown something, so what comes after is another try. */
  #again = false
  #interrupted = false
  #closed = false

  constructor(options: ClientOptions) {
    this.#options = options
    this.#ahead = options.ahead ?? 2
    void this.#connect()
  }

  get kind(): PictureSource['kind'] | undefined {
    return this.#source?.kind
  }

  /** True after a stream which had delivered frames loses its connection, even if it later recovers. */
  get interrupted() {
    return this.#interrupted
  }

  /** In pixels of the screen. */
  resize(width: number, height: number) {
    if (width === this.#size[0] && height === this.#size[1]) return
    this.#size = [width, height]
    this.#changed = true
    this.#schedule()
  }

  /** Returns its number: pictures with this or a higher one show it. */
  add(event: InputEvent): number {
    if (!this.#closed) {
      this.#events.push(event)
      this.#schedule()
    }
    return ++this.#input
  }

  close() {
    this.#closed = true
    this.#source?.close()
    if (this.#frame !== undefined) cancelAnimationFrame(this.#frame)
  }

  async #connect() {
    this.#received = this.#asked = 0
    this.#nextPicture = 0
    let over = false
    const listener: Listener = {
      picture: (data) => this.#take(data),
      ended: () => {
        over = true
        this.#lost()
      },
    }
    try {
      const { viewport, only } = this.#options
      const source = await openSource(viewport, listener, { only, again: this.#again, page: this.#page })
      if (this.#closed) return source.close()
      if (over) return
      this.#source = source
      this.#changed = true
      this.#send()
    } catch (error) {
      console.warn('The viewport has no connection', error)
      this.#lost()
    }
  }

  #lost() {
    this.#source = undefined
    if (this.#closed) return
    this.#interrupted ||= this.#again
    const delay = RETRIES[this.#retries++]
    if (delay === undefined) {
      this.close()
      this.#options.ended?.()
    } else setTimeout(() => !this.#closed && void this.#connect(), delay)
  }

  #take(data: ArrayBuffer) {
    const picture = readPicture(data)
    this.#received = picture.number
    this.#retries = 0
    this.#again = true
    try {
      this.#options.paint(picture)
    } finally {
      // A mistake in what is done with the picture doesn't stop the next one
      if (this.#due) this.#send()
    }
  }

  #schedule() {
    this.#frame ??= requestAnimationFrame((now) => {
      this.#frame = undefined
      this.#due = true
      this.#send(now)
    })
  }

  #ready(now: number) {
    const rate = this.#options.frameRate?.()
    const interval = rate !== undefined && Number.isFinite(rate) ? 1000 / Math.min(240, Math.max(20, rate)) : 0
    if (this.#interval !== interval) {
      this.#interval = interval
      this.#nextPicture = 0
    }
    // Browser timestamps are rounded. Carry the fraction across refreshes for
    // rates like 45 on a 60 Hz display, but skip missed intervals after a stall.
    if (now + 0.5 < this.#nextPicture) return false
    this.#nextPicture = (now - this.#nextPicture < interval ? this.#nextPicture : now) + interval
    return true
  }

  #send(now = performance.now()) {
    if (!this.#source) return
    const room = this.#due && this.#asked < this.#received + this.#ahead
    const asks = room && this.#ready(now)
    // Input and resize still travel every display frame, even at a low picture rate.
    if (room) this.#due = false
    if (asks) this.#asked++
    if (asks || this.#changed || this.#events.length) {
      this.#source.request({ size: this.#size, pictures: this.#asked, input: this.#input, events: this.#events })
      this.#events = []
      this.#changed = false
    }
    // Until the next frame of the screen nothing more may be asked for. At rest this ends, since no picture comes
    if (!this.#due) this.#schedule()
  }
}
