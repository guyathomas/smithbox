import { toRgba, type Picture } from './picture'

export interface Painter {
  readonly kind: 'webgl' | '2d'
  /** A lost context can silently discard paint calls. */
  available(): boolean
  /** Shows a picture over the whole canvas, which gets `size` pixels. */
  paint(picture: Picture, size: readonly [number, number]): void
  /** Draw the same picture again from its resident textures. WebGL only. */
  redraw?(): void
  /** Waits until what was painted is done. Slow: only for measuring. */
  finish(): void
  /** A page can only have a few with WebGL, and a new one would take it from the oldest. */
  close(): void
}

/** WebGL uploads without touching each pixel. A canvas that had WebGL once can't be painted without it. */
export function createPainter(canvas: HTMLCanvasElement, { webgl = true, desynchronized = false } = {}): Painter {
  const options = { alpha: false, antialias: false, depth: false, stencil: false, desynchronized }
  const gl = webgl ? (canvas.getContext('webgl2', options) as WebGL2RenderingContext | null) : null
  return gl ? webglPainter(canvas, gl) : flatPainter(canvas)
}

const VERTEX = `#version 300 es
out vec2 uv;
void main() {
  uv = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}`

const FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D first;   // The whole picture, or its brightness
uniform sampler2D blues;
uniform sampler2D reds;
uniform bool planes;
uniform vec2 half_;        // From the picture to the planes of colour, which are rounded up
in vec2 uv;
out vec4 color;
void main() {
  if (!planes) {
    color = vec4(texture(first, uv).rgb, 1.0);
    return;
  }
  float light = texture(first, uv).r;
  float blue = texture(blues, uv * half_).r - 128.0 / 255.0;
  float red = texture(reds, uv * half_).r - 128.0 / 255.0;
  color = vec4(light + 1.5748 * red, light - 0.1873 * blue - 0.4681 * red, light + 1.8556 * blue, 1.0);
}`

/** A texture that is made again when it has to have another size. */
class Plane {
  #texture: WebGLTexture | null = null
  #shape = ''

  constructor(
    readonly gl: WebGL2RenderingContext,
    readonly unit: number,
  ) {}

  close() {
    this.gl.deleteTexture(this.#texture)
    this.#texture = null
    this.#shape = ''
  }

  upload(width: number, height: number, stride: number, pixels: Uint8Array, rgba: boolean) {
    const { gl } = this
    gl.activeTexture(gl.TEXTURE0 + this.unit)
    const shape = `${width} ${height} ${rgba}`
    if (shape !== this.#shape) {
      gl.deleteTexture(this.#texture)
      this.#texture = gl.createTexture()
      this.#shape = shape
      gl.bindTexture(gl.TEXTURE_2D, this.#texture)
      gl.texStorage2D(gl.TEXTURE_2D, 1, rgba ? gl.RGBA8 : gl.R8, width, height)
      // Smooth for pictures that are smaller than the canvas. One of the same size stays as it is
      for (const filter of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) {
        gl.texParameteri(gl.TEXTURE_2D, filter, gl.LINEAR)
      }
      for (const wrap of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) {
        gl.texParameteri(gl.TEXTURE_2D, wrap, gl.CLAMP_TO_EDGE)
      }
    }
    gl.pixelStorei(gl.UNPACK_ROW_LENGTH, rgba ? stride / 4 : stride)
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, rgba ? gl.RGBA : gl.RED, gl.UNSIGNED_BYTE, pixels)
  }
}

function webglPainter(canvas: HTMLCanvasElement, gl: WebGL2RenderingContext): Painter {
  let planes: Plane[] = []
  let program: WebGLProgram | null = null
  let isPlanes: WebGLUniformLocation | null = null
  let half: WebGLUniformLocation | null = null

  function prepare() {
    program = gl.createProgram()
    for (const [type, source] of [
      [gl.VERTEX_SHADER, VERTEX],
      [gl.FRAGMENT_SHADER, FRAGMENT],
    ] as const) {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, source)
      gl.compileShader(shader)
      gl.attachShader(program, shader)
      // The program keeps its attached shaders until it is deleted.
      gl.deleteShader(shader)
    }
    gl.linkProgram(program)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
      throw new Error(`The picture's shader is wrong: ${gl.getProgramInfoLog(program)}`)
    }
    gl.useProgram(program)
    for (const [unit, name] of ['first', 'blues', 'reds'].entries()) {
      gl.uniform1i(gl.getUniformLocation(program, name), unit)
    }
    isPlanes = gl.getUniformLocation(program, 'planes')
    half = gl.getUniformLocation(program, 'half_')
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1)
    planes = [0, 1, 2].map((unit) => new Plane(gl, unit))
  }

  prepare()
  canvas.addEventListener('webglcontextrestored', prepare)
  return {
    kind: 'webgl',
    available: () => !gl.isContextLost(),
    paint(picture, size) {
      resize(canvas, size)
      const { width, height, stride, pixels, format } = picture
      const isYuv = format === 'planes'
      planes[0]!.upload(width, height, stride, pixels, !isYuv)
      if (isYuv) {
        const [columns, rows] = [Math.ceil(width / 2), Math.ceil(height / 2)]
        const blues = stride * height
        const reds = blues + (stride / 2) * rows
        planes[1]!.upload(columns, rows, stride / 2, pixels.subarray(blues, reds), false)
        planes[2]!.upload(columns, rows, stride / 2, pixels.subarray(reds), false)
        gl.uniform2f(half, width / 2 / columns, height / 2 / rows)
      }
      gl.uniform1i(isPlanes, isYuv ? 1 : 0)
      gl.viewport(0, 0, canvas.width, canvas.height)
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
    redraw() {
      gl.drawArrays(gl.TRIANGLES, 0, 3)
    },
    finish() {
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4))
    },
    close() {
      canvas.removeEventListener('webglcontextrestored', prepare)
      if (gl.isContextLost()) return
      // Release the textures and backing store even when the browser keeps
      // the detached canvas alive or doesn't provide WEBGL_lose_context.
      for (const plane of planes) plane.close()
      gl.useProgram(null)
      gl.deleteProgram(program)
      canvas.width = canvas.height = 1
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    },
  }
}

function flatPainter(canvas: HTMLCanvasElement): Painter {
  const context = canvas.getContext('2d', { alpha: false })
  const buffer = document.createElement('canvas')
  const bufferContext = buffer.getContext('2d', { alpha: false })
  const available = (ctx: CanvasRenderingContext2D | null) => !!ctx && !ctx.isContextLost?.()
  let scaled = false
  return {
    kind: '2d',
    available: () => available(context) && (!scaled || available(bufferContext)),
    paint(picture, size) {
      resize(canvas, size)
      const image = new ImageData(toRgba(picture), picture.width, picture.height)
      if (picture.width === canvas.width && picture.height === canvas.height) {
        context?.putImageData(image, 0, 0)
        return
      }
      scaled = true
      resize(buffer, [picture.width, picture.height])
      bufferContext?.putImageData(image, 0, 0)
      context?.drawImage(buffer, 0, 0, canvas.width, canvas.height)
    },
    finish() {
      context?.getImageData(0, 0, 1, 1)
    },
    close() {},
  }
}

/** Setting it clears the canvas, also when it is the same. */
function resize(canvas: HTMLCanvasElement, [width, height]: readonly [number, number]) {
  if (canvas.width !== width) canvas.width = width
  if (canvas.height !== height) canvas.height = height
}
