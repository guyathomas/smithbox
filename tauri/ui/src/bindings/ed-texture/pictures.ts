// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type OfTexture = { texture: number, };

export type TextureLevel = { width: number, height: number, 
/**
 * The textures of an array, the six faces of each cube, or the slices of a volume, which get fewer with each level.
 */
slices: number, };

/**
 * What there is to see of a texture.
 */
export type TextureLevels = { format: string, 
/**
 * `Texture`, `Cubemap`, `Volume` or `TextureArray`, as the TPF says.
 */
kind: string, 
/**
 * The mip levels, the largest first.
 */
levels: Array<TextureLevel>, };

/**
 * A part of a texture. Its place is in pixels of the largest level.
 */
export type TexturePart = { texture: number, 
/**
 * Null for the one that fits the zoom.
 */
level: number | null, 
/**
 * How many pixels of the screen one of the largest level takes.
 */
zoom: number, slice: number, x: number, y: number, width: number, height: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/image/info': 'task',
  'texture/image/pixels': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'texture/image/info': { args: OfTexture; result: TextureLevels }
    'texture/image/pixels': { args: TexturePart; result: ArrayBuffer }
  }
}
