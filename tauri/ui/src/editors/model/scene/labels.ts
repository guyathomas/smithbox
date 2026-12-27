import type { ModelLabel } from '../../../bindings/ed-model/scene'
import type { PictureInfo } from '$lib/viewport/canvas'

/** In parts of the picture from its top left. Nothing for what is behind the camera or beside the picture. */
export function placeOf(
  [x, y, z]: ModelLabel['at'],
  { view, projection }: Pick<PictureInfo, 'view' | 'projection'>,
): { left: number; top: number } | undefined {
  // The matrices are in columns
  const row = (matrix: Float32Array, at: number, [x, y, z, w]: readonly number[]) =>
    matrix[at]! * x! + matrix[at + 4]! * y! + matrix[at + 8]! * z! + matrix[at + 12]! * w!
  const all = [0, 1, 2, 3]
  const seen = all.map((at) => row(view, at, [x, y, z, 1]))
  const [clipX, clipY, , w] = all.map((at) => row(projection, at, seen)) as [number, number, number, number]
  if (!(w > 0)) return undefined
  const [left, top] = [(clipX / w + 1) / 2, (1 - clipY / w) / 2]
  return left >= 0 && left <= 1 && top >= 0 && top <= 1 ? { left, top } : undefined
}
