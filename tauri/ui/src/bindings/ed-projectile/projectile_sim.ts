// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * Turns a bullet of the selected spell on, which plays it from the beginning, or off.
 */
export type EnableSpellBullet = { 
/**
 * The spell, which has to be the selected row.
 */
row: number, 
/**
 * Its ID in the game.
 */
bullet: number, enabled: boolean, };

export type PlaybackControl = { "kind": "Toggle" } | { "kind": "Pause" } | { "kind": "Stop" } | { "kind": "Seek", time: number, };

/**
 * A param of bullets or spells.
 */
export type ProjectileParam = { doc: DocId, name: string, isSpells: boolean, };

/**
 * The params the editor can show. Which these are changes with a `view-changed` of the editor `param`, when the params were read
 * again, and not with what is in them, so there are no `docs`.
 */
export type ProjectileParamList = { params: Array<ProjectileParam>, version: number, };

/**
 * Shows a row, or without one nothing.
 */
export type SelectProjectile = { row: number | null, };

/**
 * What the bullet rows leave to the animation and the shooter, which differs between the games.
 */
export type SetupFields = { fixedEmitRadius: boolean, emitterDuration: boolean, distanceScale: boolean, distanceUpEffect: boolean, };

/**
 * The simulation of the selected row. It changes with every `view-changed` of the editor and of the editor `param` (the params
 * were read again), with its `docs`, with the settings, and its texts with the language (`locale-changed`).
 */
export type ShownProjectile = { row: ShownProjectileRow | null, 
/**
 * Whether there is a simulation, which can be one without tracks.
 */
simulated: boolean, 
/**
 * A text to show in the place of a simulation. There is none either when all bullets of a spell are off, or their param
 * is missing, but that needs no words.
 */
problem: string | null, 
/**
 * The bullets in the slots of a spell.
 */
spellBullets: Array<SpellBulletState>, 
/**
 * The param that the bullets are in.
 */
bullets: ProjectileParam | null, 
/**
 * Which settings the bullets have a use for.
 */
setup: SetupFields, 
/**
 * What the simulation couldn't follow.
 */
notes: Array<string>, tracks: Array<TrackInfo>, 
/**
 * In seconds.
 */
duration: number, playing: boolean, 
/**
 * Where playback is, in seconds. While it plays this is only true for a moment.
 */
time: number, 
/**
 * Another number means another simulation.
 */
simulation: number, version: number, docs: Array<DocId>, };

export type ShownProjectileRow = { doc: DocId, 
/**
 * The name of its param.
 */
param: string, isSpell: boolean, row: number, 
/**
 * In the game.
 */
id: number, 
/**
 * The ID and the name.
 */
label: string, };

export type SpellBulletState = { 
/**
 * In the game.
 */
id: number, label: string, enabled: boolean, };

/**
 * A bullet that was fired.
 */
export type TrackInfo = { 
/**
 * Its row in the project. `None` when it is gone since.
 */
row: number | null, 
/**
 * In the game.
 */
id: number, 
/**
 * When it was fired and what.
 */
label: string, 
/**
 * Where it came from and how it ended, in several lines.
 */
description: string, 
/**
 * Red, green and blue, from 0 to 1.
 */
color: [number, number, number], 
/**
 * In seconds, like `end`.
 */
start: number, end: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'projectile/params': 'query',
  'projectile/shown': 'query',
  'projectile/select': 'edit',
  'projectile/spell-bullet': 'edit',
  'projectile/play': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'projectile/params': { args: null; result: ProjectileParamList }
    'projectile/shown': { args: null; result: ShownProjectile }
    'projectile/select': { args: SelectProjectile; result: null }
    'projectile/spell-bullet': { args: EnableSpellBullet; result: null }
    'projectile/play': { args: PlaybackControl; result: null }
  }
}
