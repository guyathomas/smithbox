/** CameraTransform.EulerRotation.Y from the view's right vector.
 * The horizontal length is independent of pitch, including a top-down view. */
export function compassRotation(view: Float32Array, north: number) {
  const yaw = Math.atan2(-view[8]!, view[0]!)
  return (north * Math.PI) / 180 - yaw
}
