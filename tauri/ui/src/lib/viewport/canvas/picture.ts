/** A picture as it comes from Rust: `crates/sb-render/src/presenter/protocol.rs` is the other end. */
export interface PictureInfo {
  /** Counted up from 1 since the page connected. */
  number: number
  /** Up to which of the page's events it shows. */
  input: number
  width: number
  height: number
  /** The view is at rest, and this is as good as it gets. */
  isFinal: boolean
  /** Milliseconds it took to draw, and then until the graphics card was done. */
  drawTime: number
  waitTime: number
  /** The camera, in columns, for labels over the picture. */
  view: Float32Array
  projection: Float32Array
}

export interface Picture extends PictureInfo {
  /** RGBA, or a plane of brightness and two of colour at half the size (`Planes.wgsl`). */
  format: 'rgba' | 'planes'
  /** Bytes from one row to the next; half of it in the planes of colour. */
  stride: number
  pixels: Uint8Array<ArrayBuffer>
}

const FORMATS = ['rgba', 'planes'] as const

export function readPicture(data: ArrayBuffer): Picture {
  // The page only runs on little endian machines, as WebView2 and WebKit do
  const [start, number, input, width, height, format, stride, isFinal, draw, wait] = new Uint32Array(data, 0, 10)
  return {
    number: number!,
    input: input!,
    width: width!,
    height: height!,
    format: FORMATS[format!]!,
    stride: stride!,
    isFinal: isFinal === 1,
    drawTime: draw! / 1000,
    waitTime: wait! / 1000,
    view: new Float32Array(data, 11 * 4, 16),
    projection: new Float32Array(data, 27 * 4, 16),
    pixels: new Uint8Array(data, start),
  }
}

/** The bytes of a picture as RGBA without gaps, for where there is no WebGL. */
export function toRgba({ format, width, height, stride, pixels }: Picture): Uint8ClampedArray<ArrayBuffer> {
  const rgba = new Uint8ClampedArray(width * height * 4)
  if (format === 'rgba') {
    for (let y = 0; y < height; y++) {
      rgba.set(pixels.subarray(y * stride, y * stride + width * 4), y * width * 4)
    }
    // What a scene leaves there means nothing, but the browser would take it for transparency
    for (let i = 3; i < rgba.length; i += 4) rgba[i] = 255
    return rgba
  }
  const blues = stride * height
  const reds = blues + (stride / 2) * Math.ceil(height / 2)
  for (let y = 0, to = 0; y < height; y++) {
    const colors = (y >> 1) * (stride / 2)
    for (let x = 0; x < width; x++, to += 4) {
      const light = pixels[y * stride + x]!
      const blue = pixels[blues + colors + (x >> 1)]! - 128
      const red = pixels[reds + colors + (x >> 1)]! - 128
      rgba[to] = light + 1.5748 * red
      rgba[to + 1] = light - 0.1873 * blue - 0.4681 * red
      rgba[to + 2] = light + 1.8556 * blue
      rgba[to + 3] = 255
    }
  }
  return rgba
}
