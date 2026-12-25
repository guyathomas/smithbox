export interface IconPicture {
  image: ImageData
  /** Where it is from, for the user. */
  about: string
}

/** An answer of `texture/icon/picture`: the width, the height, the pixels and a text. No bytes when there is no icon. */
export function readIcon(answer: ArrayBuffer): IconPicture | null {
  if (!answer.byteLength) return null
  const head = new DataView(answer)
  const [width, height] = [head.getUint32(0, true), head.getUint32(4, true)]
  const size = width * height * 4
  return {
    image: new ImageData(new Uint8ClampedArray(answer, 8, size), width, height),
    about: new TextDecoder().decode(new Uint8Array(answer, 8 + size)),
  }
}
