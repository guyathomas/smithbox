import type { Settings, Vector3 } from '../../../bindings/sb-settings/settings'

type KeyOf<T> = { [K in keyof Settings]: Settings[K] extends T ? K : never }[keyof Settings]

export type NumberKey = KeyOf<number>
export type CheckKey = KeyOf<boolean>
export type ColorKey = KeyOf<Vector3>
