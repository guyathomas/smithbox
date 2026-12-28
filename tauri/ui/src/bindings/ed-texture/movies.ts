// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AddItemIcon = { view: number, id: number, 
/**
 * Null only puts the icon that a sheet has into the movies.
 */
image: string | null, 
/**
 * The layout of the sheet for a new cell. Null takes the first one with room for it.
 */
atlas: number | null, };

export type CheckMovies = { view: number, source: MovieSource, };

/**
 * What an edit is about.
 */
export type EditMovie = { 
/**
 * The view whose history gets the edit.
 */
view: number, movie: DocId, frames: MovieFrames, 
/**
 * The placements from the outermost instance to the one to edit. Not needed for a label.
 */
instance: Array<number>, edit: MovieEdit, };

export type GameFileCheck = { 
/**
 * Game-facing name, or the file and its binder ID.
 */
name: string, 
/**
 * File in the game's virtual file system.
 */
path: string, modified: boolean, bytes: number | null, error: string | null, 
/**
 * Inclusive entry IDs of an FMG. An empty one has no range.
 */
range: [number, number] | null, };

export type GameFileChecks = { game: string, 
/**
 * Whether the C# source has a profile for this game.
 */
supported: boolean, files: Array<GameFileCheck>, };

/**
 * How an import went.
 */
export type ImportReport = { 
/**
 * How many files are in the step. Nothing changed when it is 0.
 */
applied: number, files: number, 
/**
 * One line for each file that failed.
 */
failed: Array<string>, 
/**
 * All of it, for the user.
 */
message: string, };

export type InstanceOf = { movie: DocId, frames: MovieFrames, 
/**
 * The placements from the outermost instance to this one.
 */
instance: Array<number>, };

export type ItemIcon = { id: number, };

export type ItemIconMovie = { name: string, hasPage: boolean, shows: boolean, };

/**
 * A sheet with icons of items.
 */
export type ItemIconSheet = { 
/**
 * Its layout.
 */
atlas: number, name: string, icons: number, 
/**
 * It has a cell for the icon.
 */
hasIcon: boolean, };

/**
 * What there is for an icon. It changes with its documents.
 */
export type ItemIconState = { 
/**
 * The name of its cell.
 */
name: string, movies: Array<ItemIconMovie>, 
/**
 * The pages that the movies have. A page has a thousand icons.
 */
pages: Array<number>, 
/**
 * Those with icons first.
 */
sheets: Array<ItemIconSheet>, docs: Array<DocId>, };

/**
 * What an instance shows.
 */
export type MovieCharacter = { "kind": "Sprite" } | { "kind": "Image", file: string, width: number, height: number, } | { "kind": "Shape", fill: MovieFill | null, } | { "kind": "Text", 
/**
 * With tags if `html`.
 */
text: string, html: boolean, 
/**
 * In pixels, or 0 for one that isn't in the file.
 */
fontHeight: number, 
/**
 * Left, right, center and justified are 0 to 3.
 */
align: number, margin: number, 
/**
 * From 0 to 1.
 */
color: [number, number, number, number], } | { "kind": "Other", name: string, };

/**
 * What can be edited of a character, which changes for all of its instances.
 */
export type MovieCharacterFields = { "kind": "Sprite", id: number, frames: number, uses: number, labels: Array<MovieLabel>, } | { "kind": "Text", left: number, top: number, width: number, height: number, 
/**
 * Null when the file has none. So are the next two.
 */
fontHeight: number | null, align: number | null, 
/**
 * RRGGBBAA.
 */
color: string | null, text: string, font: string | null, } | { "kind": "Image", file: string, width: number, height: number, } | { "kind": "Shape", 
/**
 * Of its tag, 1 to 4.
 */
version: number, fill: string | null, 
/**
 * The image it is filled with.
 */
file: string | null, };

/**
 * An edit of an instance or of the character it shows. Lengths are in pixels.
 */
export type MovieEdit = { "kind": "Move", x: number, y: number, whole: boolean, } | { "kind": "X", value: number, whole: boolean, } | { "kind": "Y", value: number, whole: boolean, } | { "kind": "ScaleX", value: number, } | { "kind": "ScaleY", value: number, } | { "kind": "Rotation", value: number, } | { "kind": "Multiply", channel: number, value: number, } | { "kind": "Add", channel: number, value: number, } | { "kind": "Name", value: string, } | { "kind": "Label", tag: number, value: string, } | { "kind": "TextLeft", value: number, } | { "kind": "TextTop", value: number, } | { "kind": "TextWidth", value: number, } | { "kind": "TextHeight", value: number, } | { "kind": "FontHeight", value: number, } | { "kind": "Align", value: number, } | { "kind": "TextColor", value: string, } | { "kind": "InitialText", value: string, } | { "kind": "ImageFile", value: string, };

/**
 * The first fill of a shape. The rest of the shape isn't drawn.
 */
export type MovieFill = { "kind": "Solid", color: [number, number, number, number], } | { "kind": "Gradient", color: [number, number, number, number], } | { "kind": "Bitmap", file: string, width: number, height: number, matrix: [number, number, number, number, number, number], } | { "kind": "Other" };

/**
 * Which frames are shown.
 */
export type MovieFrames = { 
/**
 * Of the movie.
 */
root: number, 
/**
 * Of sprites by their id. The others show their first one.
 */
sprites: { [key in number]: number }, };

/**
 * An image that was found.
 */
export type MovieImage = { 
/**
 * The cell or texture and its file, for the user.
 */
source: string, width: number, height: number, 
/**
 * It is shown in place of the one that was asked for.
 */
substitute: boolean, };

export type MovieImageName = { name: string, };

export type MovieImageNames = { names: Array<string>, 
/**
 * Without the user's substitutes.
 */
exact: boolean, };

/**
 * An image that a movie defines.
 */
export type MovieImageUse = { file: string, width: number, height: number, };

/**
 * Everything about an instance that the list doesn't have.
 */
export type MovieInstance = { 
/**
 * The names from the outermost instance, as the game finds it.
 */
path: string, 
/**
 * What it shows. Null when the movie doesn't define that.
 */
shows: string | null, 
/**
 * The id of the sprite that it is in, or 0 for none.
 */
sprite: number, 
/**
 * How often that sprite is placed. An edit of the instance changes all of them.
 */
spriteUses: number, 
/**
 * Effects that aren't drawn.
 */
filters: Array<string>, blendMode: number | null, className: string | null, scale: [number, number], 
/**
 * In degrees.
 */
rotation: number, 
/**
 * What red, green, blue and alpha are multiplied with, where 256 changes nothing, and what is added then.
 */
multiply: [number, number, number, number], add: [number, number, number, number], character: MovieCharacterFields | null, };

/**
 * The name of a frame.
 */
export type MovieLabel = { 
/**
 * The number of its tag, for an edit.
 */
tag: number, frame: number, name: string, };

export type MovieMode = { view: number, 
/**
 * The view shows a movie, and not a texture.
 */
movies: boolean, };

/**
 * An instance on the display list. Its places are in pixels.
 */
export type MovieNode = { 
/**
 * The index of the instance that this one is in. That one comes before it.
 */
parent: number | null, 
/**
 * The placement that made the instance. Those from the outermost instance to this one say which one it is.
 */
origin: number, depth: number, character: number, name: string | null, 
/**
 * It is a mask for the depths up to this one.
 */
clipDepth: number | null, hidden: boolean, 
/**
 * How many placements move it, over all frames.
 */
keyframes: number, 
/**
 * It or its placement has filters, which aren't drawn.
 */
filters: boolean, 
/**
 * In the instance that this one is in.
 */
local: [number, number, number, number, number, number], world: [number, number, number, number, number, number], 
/**
 * A color is multiplied with this, and then the other is added, both from 0 to 1.
 */
mult: [number, number, number, number], add: [number, number, number, number], 
/**
 * Left, top, right and bottom of what it shows, before `world`. Sprites have none.
 */
bounds: [number, number, number, number] | null, 
/**
 * The same on the stage, with everything in it.
 */
worldBounds: [number, number, number, number] | null, 
/**
 * Not hidden, a mask, transparent, or in one that is.
 */
drawn: boolean, 
/**
 * It or something in it shows something.
 */
shows: boolean, };

export type MoviePlaceholder = { placeholder: string, };

/**
 * A movie at a frame. It changes with its document.
 */
export type MovieScene = { 
/**
 * Left, top, right and bottom in pixels.
 */
stage: [number, number, number, number], frameRate: number, 
/**
 * Of SWF.
 */
version: number, frameCount: number, labels: Array<MovieLabel>, 
/**
 * Back to front, and each one before those in it.
 */
nodes: Array<MovieNode>, 
/**
 * Those that the scene shows, by their ids. One that the movie doesn't define isn't there.
 */
characters: { [key in number]: MovieCharacter }, 
/**
 * All images of the movie by their names, each name once.
 */
images: Array<MovieImageUse>, };

export type MovieSource = "Selected" | "Saved";

/**
 * What a view shows of the movies. It changes with every `view-changed` of the view.
 */
export type MovieState = { 
/**
 * The view shows a movie, and not a texture.
 */
movies: boolean, 
/**
 * The path of the movie, which it also has while it shows textures.
 */
path: string | null, 
/**
 * Null when the movie isn't open: `texture/movie/read` opens it.
 */
doc: DocId | null, };

export type MovieSubstitute = { 
/**
 * The name of an image without its extensions. `*` stands for any characters.
 */
placeholder: string, 
/**
 * The image to show.
 */
substitute: string, };

/**
 * The images that the user wants to see in place of others.
 */
export type MovieSubstitutes = { 
/**
 * The file they are kept in.
 */
path: string, entries: Array<MovieSubstitute>, };

export type OfTextureView = { view: number, };

export type SceneOf = { movie: DocId, frames: MovieFrames, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/movies/any': 'query',
  'texture/movie/state': 'query',
  'texture/movie/mode': 'edit',
  'texture/movie/read': 'task',
  'texture/movie/scene': 'query',
  'texture/movie/instance': 'query',
  'texture/movie/edit': 'edit',
  'texture/movie/images/version': 'query',
  'texture/movie/images/reload': 'edit',
  'texture/movie/images': 'task',
  'texture/movie/images/names': 'task',
  'texture/movie/image/pixels': 'task',
  'texture/movie/substitutes': 'query',
  'texture/movie/substitutes/set': 'edit',
  'texture/movie/substitutes/remove': 'edit',
  'texture/item-icon/scan': 'task',
  'texture/item-icon/state': 'query',
  'texture/item-icon/add': 'task',
  'texture/reload/check': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/movies/any': { args: null; result: boolean }
    'texture/movie/state': { args: OfTextureView; result: MovieState }
    'texture/movie/mode': { args: MovieMode; result: null }
    'texture/movie/scene': { args: SceneOf; result: MovieScene }
    'texture/movie/instance': { args: InstanceOf; result: MovieInstance | null }
    'texture/movie/edit': { args: EditMovie; result: Changes | null }
    'texture/movie/images/version': { args: null; result: string }
    'texture/movie/images/reload': { args: null; result: null }
    'texture/movie/substitutes': { args: null; result: MovieSubstitutes }
    'texture/movie/substitutes/set': { args: MovieSubstitute; result: null }
    'texture/movie/substitutes/remove': { args: MoviePlaceholder; result: null }
    'texture/item-icon/state': { args: ItemIcon; result: ItemIconState | null }
  }
  interface ProjectTasks {
    'texture/movie/read': { args: OfTextureView; result: null }
    'texture/movie/images': { args: MovieImageNames; result: Array<MovieImage | null> }
    'texture/movie/images/names': { args: null; result: Array<string> }
    'texture/movie/image/pixels': { args: MovieImageName; result: ArrayBuffer }
    'texture/item-icon/scan': { args: null; result: boolean }
    'texture/item-icon/add': { args: AddItemIcon; result: ImportReport }
    'texture/reload/check': { args: CheckMovies; result: GameFileChecks }
  }
}
