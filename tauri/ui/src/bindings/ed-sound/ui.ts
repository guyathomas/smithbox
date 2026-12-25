// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode } from '../contract'

export type BankStateName = "NotRead" | "Reading" | "Read" | "Failed";

/**
 * What a link asked the search to find.
 */
export type FindSounds = { text: string, 
/**
 * Each has another, so that the same text can be asked for again.
 */
number: number, };

export type FoldSoundBanks = { view: number, 
/**
 * The row of a group in `sound/banks`. All of them without one.
 */
row: number | null, open: boolean, };

export type GoToSound = { view: number, 
/**
 * A sound or an event of the bank that the view shows.
 */
id: number, };

export type OfSoundView = { view: number, };

export type OpenSoundViews = { views: Array<number>, active: number, };

export type PlaySoundEventsOnly = { view: number, on: boolean, };

export type SearchInSoundView = { view: number, list: SearchedSounds, search: SoundSearch, };

export type SearchedSounds = "Banks" | "Sounds" | "Events";

export type ShowSoundTab = { view: number, tab: SoundTab, };

/**
 * The number that a sound has in params and animations, and the name the project gives it.
 */
export type SoundAlias = { number: string, name: string, };

export type SoundBankInfo = { 
/**
 * Its row in the list of banks.
 */
id: number, name: string, 
/**
 * What it is for: a character, an asset or a map.
 */
alias: string | null, path: string, 
/**
 * Whether it is a bank of Wwise, whose sounds are wem files.
 */
isWwise: boolean, state: BankStateName, error: AppError | null, 
/**
 * Whether there is a list of events.
 */
hasEvents: boolean, soundCount: number, eventCount: number, };

/**
 * A line: what it is, and its value.
 */
export type SoundFact = { name: string, value: string, };

/**
 * An event that plays a sound, or a sound that an event plays. `sound/view/go` shows it.
 */
export type SoundLink = { id: number, text: string, canPlay: boolean, };

/**
 * What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
 */
export type SoundPanel = { bank: SoundBankInfo | null, 
/**
 * The id of the selected sound.
 */
sound: number | null, event: number | null, eventName: string | null, 
/**
 * How many of the selected event's sounds can be heard.
 */
eventSounds: number, tab: SoundTab, 
/**
 * What Play plays: the selected sound, or the first one of the selected event.
 */
toPlay: number | null, playOnly: boolean, searches: SoundSearches, 
/**
 * Whether a group of banks is closed.
 */
isFolded: boolean, bankCount: number, isWwise: boolean, find: FindSounds | null, docs: Array<DocId>, version: number, };

export type SoundProperties = { bank: Array<SoundFact>, 
/**
 * Whether the rest is about an event. Null when nothing is selected.
 */
shown: SoundTab | null, facts: Array<SoundFact>, 
/**
 * The events that play the sound, or the sounds that the event plays.
 */
links: Array<SoundLink>, 
/**
 * How many more there are.
 */
more: number, 
/**
 * Null when the name has no number, so that it can't have an alias.
 */
alias: SoundAlias | null, 
/**
 * What the decoder says about the sound. Null until `sound/view/info` has asked it.
 */
decoder: Array<SoundFact> | null, decoderError: string | null, };

export type SoundSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

export type SoundSearches = { banks: SoundSearch, sounds: SoundSearch, events: SoundSearch, };

export type SoundTab = "Sounds" | "Events";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'sound/view/open': 'edit',
  'sound/view/close': 'edit',
  'sound/view/activate': 'edit',
  'sound/view/search': 'edit',
  'sound/view/tab': 'edit',
  'sound/view/play-only': 'edit',
  'sound/view/fold': 'edit',
  'sound/view/go': 'edit',
  'sound/view/read': 'task',
  'sound/view/info': 'task',
  'sound/views': 'query',
  'sound/view': 'query',
  'sound/view/listed': 'query',
  'sound/files/status-version': 'query',
  'sound/properties': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'sound/view/open': { args: null; result: number }
    'sound/view/close': { args: OfSoundView; result: null }
    'sound/view/activate': { args: OfSoundView; result: null }
    'sound/view/search': { args: SearchInSoundView; result: null }
    'sound/view/tab': { args: ShowSoundTab; result: null }
    'sound/view/play-only': { args: PlaySoundEventsOnly; result: null }
    'sound/view/fold': { args: FoldSoundBanks; result: null }
    'sound/view/go': { args: GoToSound; result: null }
    'sound/views': { args: null; result: OpenSoundViews }
    'sound/view': { args: OfSoundView; result: SoundPanel }
    'sound/view/listed': { args: OfSoundView; result: Array<number> }
    'sound/files/status-version': { args: null; result: number }
    'sound/properties': { args: OfSoundView; result: SoundProperties | null }
  }
  interface ProjectTasks {
    'sound/view/read': { args: OfSoundView; result: null }
    'sound/view/info': { args: OfSoundView; result: null }
  }
}
