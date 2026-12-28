import { expect, onTestFinished, test, vi } from 'vitest'
import { createPainter } from '../painter'
import { readPicture, toRgba } from '../picture'
import { encode, type Color, type Sample } from './samples'

/** Quarters in four colours, with a border that isn't between two blocks of 8. */
const quarters = (width: number, height: number) => (x: number, y: number) => {
  const [left, top] = [x < width / 2, y < height / 2]
  return (top ? (left ? [250, 10, 20] : [30, 200, 40]) : left ? [20, 60, 240] : [128, 128, 128]) as Color
}

function sample(width: number, height: number, format: Sample['format']): Sample {
  return { width, height, format, color: quarters(width, height) }
}

function painterFor(canvas: HTMLCanvasElement, webgl = true) {
  const painter = createPainter(canvas, { webgl })
  onTestFinished(() => painter.close())
  return painter
}

/** The colours in the middle of the quarters. */
function middles(rgba: ArrayLike<number>, width: number, height: number): Color[] {
  return [0.25, 0.75].flatMap((y) =>
    [0.25, 0.75].map((x) => {
      const at = (Math.floor(y * height) * width + Math.floor(x * width)) * 4
      return [rgba[at]!, rgba[at + 1]!, rgba[at + 2]!] as const
    }),
  )
}

function expectColors(found: Color[], tolerance: number) {
  const expected = [
    [250, 10, 20],
    [30, 200, 40],
    [20, 60, 240],
    [128, 128, 128],
  ]
  for (const [i, color] of expected.entries()) {
    for (const [j, value] of color.entries()) {
      expect(Math.abs(found[i]![j]! - value), `quarter ${i}: ${found[i]}`).toBeLessThanOrEqual(tolerance)
    }
  }
}

function pixelsOf(canvas: HTMLCanvasElement): Uint8ClampedArray {
  const copy = document.createElement('canvas')
  ;[copy.width, copy.height] = [canvas.width, canvas.height]
  const context = copy.getContext('2d')!
  context.drawImage(canvas, 0, 0)
  return context.getImageData(0, 0, copy.width, copy.height).data
}

test('the start of a picture is read', () => {
  const picture = readPicture(encode({ ...sample(21, 13, 'planes'), number: 7, input: 5, isFinal: false }))
  const { view, projection, pixels, ...rest } = picture
  expect(rest).toEqual({
    number: 7,
    input: 5,
    width: 21,
    height: 13,
    format: 'planes',
    stride: 24,
    isFinal: false,
    drawTime: 1.5,
    waitTime: 2.5,
  })
  expect([view[0], view[15], projection[0], projection[15]]).toEqual([0, 3.75, 4, 7.75])
  expect(pixels.length).toBe(24 * 13 + 24 * 7)
})

// Sizes that are odd, and narrower than a block
for (const [width, height] of [
  [64, 48],
  [21, 13],
  [10, 10],
] as const) {
  for (const format of ['rgba', 'planes'] as const) {
    test(`${width} x ${height} as ${format} gives the same colours in each way`, () => {
      const picture = readPicture(encode(sample(width, height, format)))
      const tolerance = format === 'rgba' ? 0 : 3
      expectColors(middles(toRgba(picture), width, height), tolerance)
      for (const kind of ['webgl', '2d'] as const) {
        const canvas = document.createElement('canvas')
        const painter = painterFor(canvas, kind === 'webgl')
        expect(painter.kind).toBe(kind)
        painter.paint(picture, [width, height])
        expectColors(middles(pixelsOf(canvas), width, height), tolerance)
        // Smaller than what it is shown in, and then another size
        painter.paint(picture, [width * 2, height * 2])
        expect([canvas.width, canvas.height]).toEqual([width * 2, height * 2])
        expectColors(middles(pixelsOf(canvas), width * 2, height * 2), tolerance)
        painter.paint(readPicture(encode(sample(width + 9, height + 3, format))), [width, height])
        expectColors(middles(pixelsOf(canvas), width, height), tolerance)
        painter.finish()
      }
    })
  }
}

test('what a scene leaves in the alpha channel does not show', () => {
  const data = encode({ width: 2, height: 2, color: () => [30, 200, 40] })
  const pixels = new Uint8Array(data, 43 * 4)
  for (let i = 3; i < pixels.length; i += 4) pixels[i] = 0
  const picture = readPicture(data)
  for (const webgl of [true, false]) {
    const canvas = document.createElement('canvas')
    painterFor(canvas, webgl).paint(picture, [2, 2])
    const page = document.createElement('canvas')
    const context = page.getContext('2d')!
    context.drawImage(canvas, 0, 0)
    expect([...context.getImageData(0, 0, 1, 1).data]).toEqual([30, 200, 40, 255])
  }
})

test('a picture smaller than a block', () => {
  for (const size of [1, 3]) {
    const picture = readPicture(encode({ width: size, height: size, format: 'planes', color: () => [30, 200, 40] }))
    for (const webgl of [true, false]) {
      const canvas = document.createElement('canvas')
      painterFor(canvas, webgl).paint(picture, [size, size])
      const pixels = pixelsOf(canvas)
      for (let i = 0; i < size * size; i++) {
        for (const [j, value] of [30, 200, 40].entries()) {
          expect(Math.abs(pixels[i * 4 + j]! - value), `${size} ${i}`).toBeLessThanOrEqual(3)
        }
      }
    }
  }
})

test('a picture of the size of the canvas is not blurred', () => {
  const color = (x: number, y: number): Color => ((x + y) % 2 ? [255, 255, 255] : [0, 0, 0])
  for (const format of ['rgba', 'planes'] as const) {
    const canvas = document.createElement('canvas')
    painterFor(canvas).paint(readPicture(encode({ width: 33, height: 17, format, color })), [33, 17])
    const pixels = pixelsOf(canvas)
    for (let i = 0; i < 33 * 17; i++) {
      const white = ((i % 33) + Math.floor(i / 33)) % 2 === 1
      expect(pixels[i * 4]! > 200, `${format} ${i}`).toBe(white)
      expect(pixels[i * 4]! < 50, `${format} ${i}`).toBe(!white)
    }
  }
})

test('closing releases all three textures and the program even without the context loss extension', () => {
  const canvas = document.createElement('canvas')
  const painter = createPainter(canvas)
  const gl = canvas.getContext('webgl2')!
  const loss = gl.getExtension('WEBGL_lose_context')
  const extension = vi.spyOn(gl, 'getExtension').mockReturnValue(null)
  try {
    painter.paint(readPicture(encode(sample(20, 12, 'planes'))), [20, 12])
    const program = gl.getParameter(gl.CURRENT_PROGRAM)
    const textures = [0, 1, 2].map((unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit)
      return gl.getParameter(gl.TEXTURE_BINDING_2D)
    })
    expect(gl.isProgram(program)).toBe(true)
    expect(textures.every((texture) => gl.isTexture(texture))).toBe(true)
    painter.close()
    expect(gl.isProgram(program)).toBe(false)
    expect(textures.some((texture) => gl.isTexture(texture))).toBe(false)
    expect([canvas.width, canvas.height]).toEqual([1, 1])
  } finally {
    extension.mockRestore()
    loss?.loseContext()
  }
})
