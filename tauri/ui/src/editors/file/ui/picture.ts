/** An answer of `file/preview/picture`: the width, the height and the pixels. Null when nothing can be shown. */
export function readPicture(answer: ArrayBuffer): ImageData | null {
  if (!answer.byteLength) return null
  const head = new DataView(answer)
  const [width, height] = [head.getUint32(0, true), head.getUint32(4, true)]
  return new ImageData(new Uint8ClampedArray(answer, 8, width * height * 4), width, height)
}
