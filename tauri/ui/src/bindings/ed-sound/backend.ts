// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, HistoryId, SaveReport } from '../contract'

export type EditSound = { history: HistoryId, sound: number, };

export type ExportFormat = "Wav" | "Wem";

export type ExportReport = { folder: string, total: number, done: number, failed: number, 
/**
 * Why the first one failed, after its name.
 */
firstError: string | null, };

export type ExportSounds = { what: Exported, format: ExportFormat, 
/**
 * Asks the user without one.
 */
folder?: string, };

export type Exported = { "kind": "Sound", sound: number, } | { "kind": "Sounds", sounds: Array<number>, } | { "kind": "Event", event: number, } | { "kind": "Bank", bank: number, };

/**
 * An event that plays a sound, for lists and links.
 */
export type FoundSound = { event: string, 
/**
 * The name that the user or the app's list gives the sound.
 */
alias: string | null, bank: number, bankName: string, 
/**
 * What the bank is for: a character, an asset or a map.
 */
bankAlias: string | null, bankPath: string, 
/**
 * `Play_s000806100  (cs_main, Name)`
 */
label: string, 
/**
 * The link that opens it. With `/play` at its end it also plays it.
 */
link: string, };

export type NameSound = { 
/**
 * The number in the sound's name, as params have it: `806100`.
 */
number: string, 
/**
 * Without one, the sound loses the name it was given.
 */
name: string, };

/**
 * What a player does right now. Between two events the page counts the position on by itself.
 */
export type PlayerInfo = { state: PlayerState, 
/**
 * The last sound it had, by its id, which it may have lost.
 */
sound: number | null, name: string | null, 
/**
 * What is heard now, in seconds.
 */
position: number, 
/**
 * 0 when it isn't known.
 */
duration: number, 
/**
 * How far it can seek yet.
 */
decoded: number, isLooping: boolean, 
/**
 * From 0 to 1.
 */
volume: number, error: AppError | null, };

export type PlayerState = "Stopped" | "Loading" | "Playing" | "Paused" | "Failed";

/**
 * What the decoder says about a sound.
 */
export type SoundInfo = { sampleRate: number, channels: number, samples: number, seconds: number, encoding: string | null, 
/**
 * How it read the file.
 */
metadata: string | null, streamName: string | null, streamIndex: number, streamTotal: number, loopStart: number | null, loopEnd: number | null, };

/**
 * The number of a sound as params and animations have it.
 */
export type SoundNumber = { number: number, 
/**
 * The type that an animation or cutscene has beside it.
 */
soundType?: number, };

/**
 * What there is to know about the sounds of the project beside its lists.
 */
export type SoundOverview = { 
/**
 * The document that changes when a bank was read or saved.
 */
list: DocId, 
/**
 * The one that changes with the replaced sounds.
 */
edits: DocId, 
/**
 * The one that changes with the player.
 */
player: DocId, isWwise: boolean, 
/**
 * Whether sounds can be brought back to those of the game.
 */
canEdit: boolean, bankCount: number, streamedCount: number, editCount: number, 
/**
 * What a save writes. Null until `sound/find-edited-banks` has found the banks of the replaced sounds.
 */
filesToSave: Array<string> | null, 
/**
 * Why nothing can be played or exported as WAV.
 */
decoderError: AppError | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'sound/overview': 'query',
  'sound/load-bank': 'task',
  'sound/decoder-info': 'task',
  'sound/index': 'task',
  'sound/search': 'task',
  'sound/find': 'task',
  'sound/set-alias': 'task',
  'sound/player': 'query',
  'sound/play': 'edit',
  'sound/play-event': 'edit',
  'sound/play-number': 'task',
  'sound/pause': 'edit',
  'sound/stop': 'edit',
  'sound/seek': 'edit',
  'sound/set-volume': 'edit',
  'sound/set-loop': 'edit',
  'sound/find-edited-banks': 'task',
  'sound/revert': 'task',
  'sound/discard': 'edit',
  'sound/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'sound/overview': { args: null; result: SoundOverview }
    'sound/player': { args: null; result: PlayerInfo }
    'sound/play': { args: number; result: PlayerInfo }
    'sound/play-event': { args: number; result: PlayerInfo }
    'sound/pause': { args: null; result: PlayerInfo }
    'sound/stop': { args: null; result: PlayerInfo }
    'sound/seek': { args: number; result: PlayerInfo }
    'sound/set-volume': { args: number; result: PlayerInfo }
    'sound/set-loop': { args: boolean; result: PlayerInfo }
    'sound/discard': { args: EditSound; result: null }
  }
  interface ProjectTasks {
    'sound/load-bank': { args: number; result: null }
    'sound/decoder-info': { args: number; result: SoundInfo }
    'sound/index': { args: null; result: number }
    'sound/search': { args: string; result: Array<FoundSound> }
    'sound/find': { args: SoundNumber; result: Array<FoundSound> }
    'sound/set-alias': { args: NameSound; result: SaveReport }
    'sound/play-number': { args: SoundNumber; result: PlayerInfo }
    'sound/find-edited-banks': { args: null; result: null }
    'sound/revert': { args: EditSound; result: null }
    'sound/export': { args: ExportSounds; result: ExportReport | null }
  }
}
