import type { FrameRequest } from '../../../../bindings/sb-render/presenter'

export type Color = readonly [number, number, number]

export interface Sample {
  number?: number
  input?: number
  /** A changing component of the camera's view for orbit tests. */
  turn?: number
  width: number
  height: number
  format?: 'rgba' | 'planes'
  isFinal?: boolean
  color: (x: number, y: number) => Color
}

/** The bytes of a picture, put together as `pictures.rs` and `Planes.wgsl` do. */
export function encode(sample: Sample): ArrayBuffer {
  const { number = 1, input = 0, width, height, format = 'rgba', isFinal = true, color } = sample
  const isYuv = format === 'planes'
  const stride = isYuv ? Math.ceil(width / 8) * 8 : Math.ceil((width * 4) / 256) * 256
  const rows = Math.ceil(height / 2)
  const header = 43 * 4
  const data = new ArrayBuffer(header + stride * height + (isYuv ? stride * rows : 0))
  const words = new Uint32Array(data, 0, 11)
  words.set([header, number, input, width, height, isYuv ? 1 : 0, stride, isFinal ? 1 : 0, 1500, 2500, 0])
  const camera = new Float32Array(data, 44, 32)
  camera.set(Array.from({ length: 32 }, (_, i) => i / 4))
  if (sample.turn !== undefined) camera[0] = sample.turn
  const pixels = new Uint8Array(data, header)
  const light = ([r, g, b]: Color) => 0.2126 * r + 0.7152 * g + 0.0722 * b
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (isYuv) pixels[y * stride + x] = Math.round(light(color(x, y)))
      else pixels.set([...color(x, y), 255], y * stride + x * 4)
    }
  }
  for (let y = 0; isYuv && y < rows; y++) {
    for (let x = 0; x < stride / 2; x++) {
      const at = [0, 1, 2, 3].map((i) => {
        const [column, row] = [Math.min(x * 2 + (i & 1), width - 1), Math.min(y * 2 + (i >> 1), height - 1)]
        return color(column, row)
      })
      const mean = [0, 1, 2].map((i) => at.reduce((sum, one) => sum + one[i]!, 0) / 4) as unknown as Color
      const start = stride * height + (y * stride) / 2 + x
      pixels[start] = Math.round((mean[2] - light(mean)) / 1.8556 + 128)
      pixels[start + (rows * stride) / 2] = Math.round((mean[0] - light(mean)) / 1.5748 + 128)
    }
  }
  return data
}

/** Stands in for the real one: `FakeSocket.all` are those that were made. */
export class FakeSocket {
  static readonly OPEN = 1
  static all: FakeSocket[] = []
  /** What the next ones do. `undefined` is neither: they never answer. */
  static works: boolean | undefined = true

  readyState = 0
  binaryType = ''
  onopen: (() => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null
  onmessage: ((event: { data: ArrayBuffer }) => void) | null = null
  readonly sent: unknown[] = []

  constructor(readonly url: string) {
    FakeSocket.all.push(this)
    const { works } = FakeSocket
    if (works === undefined) return
    queueMicrotask(() => {
      this.readyState = works ? 1 : 3
      if (works) this.onopen?.()
      else this.onerror?.()
    })
  }

  static get last(): FakeSocket {
    return FakeSocket.all.at(-1)!
  }

  get requests(): FrameRequest[] {
    return this.sent.slice(1) as FrameRequest[]
  }

  send(text: string) {
    this.sent.push(JSON.parse(text))
  }

  close() {
    this.readyState = 3
  }

  /** The other end is gone. */
  end() {
    this.readyState = 3
    this.onclose?.()
  }

  give(sample: Partial<Sample>) {
    this.onmessage?.({ data: encode({ width: 4, height: 4, color: () => [9, 9, 9], ...sample }) })
  }
}
