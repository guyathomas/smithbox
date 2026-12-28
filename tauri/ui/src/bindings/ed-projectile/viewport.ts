// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Damage = { total: string, anchor: [number, number] | null, lines: Array<[string, number]>, };

export type ProjectilePicture = { simulation: number, effectsAvailable: boolean, effects: number, missing: Array<string>, previewParams: Array<DocId>, };

export type ProjectileStatus = { time: number, playing: boolean, simulation: number, stats: Stats, damage: Damage | null, error: string | null, };

export type Stats = { active: number, missing: number, particles: number, billboards: number, segments: number, batches: number, screenEffects: boolean, models: number, lights: number, drawnLights: number, };

export type SyncProjectiles = { viewport: ViewportId, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'projectile/viewport/open': 'task',
  'projectile/viewport/sync': 'task',
  'projectile/viewport/status': 'query',
  'projectile/viewport/frame': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'projectile/viewport/status': { args: ViewportId; result: ProjectileStatus }
    'projectile/viewport/frame': { args: ViewportId; result: null }
  }
  interface ProjectTasks {
    'projectile/viewport/open': { args: null; result: ViewportId }
    'projectile/viewport/sync': { args: SyncProjectiles; result: ProjectilePicture }
  }
}
