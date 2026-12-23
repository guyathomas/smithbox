// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * Sent by the page once in each of its frames, if it has input or can take another picture
 */
export type FrameRequest = { 
/**
 * The canvas in pixels of the screen
 */
size: [number, number], 
/**
 * The pictures the page can have taken when this is answered, counted from when it connected: those it has, and as
 * many as may be on the way
 */
pictures: number, 
/**
 * The number of the last of `events`. Each picture says up to which one it shows
 */
input: number, events: Array<InputEvent>, };

/**
 * Places are in pixels of the screen from the top left of the canvas.
 */
export type InputEvent = { "kind": "down", button: number, at: [number, number], modifiers: Modifiers, } | { "kind": "up", button: number, at: [number, number], modifiers: Modifiers, } | { "kind": "move", at: [number, number], by: [number, number], modifiers: Modifiers, } | { "kind": "leave" } | { "kind": "wheel", steps: number, at: [number, number], modifiers: Modifiers, } | { "kind": "keyDown", code: string, modifiers: Modifiers, } | { "kind": "keyUp", code: string, modifiers: Modifiers, } | { "kind": "blur" };

export type Modifiers = { ctrl: boolean, shift: boolean, alt: boolean, };

export type PictureArgs = { viewport: ViewportId, 
/**
 * A number that the page has made up, so that no other page is taken for it
 */
page: number, 
/**
 * The page has just begun to ask, so its counts start again
 */
first: boolean, 
/**
 * It had the viewport before. Then it doesn't take it from another page.
 */
again: boolean, request: FrameRequest, };

/**
 * What the page needs to connect
 */
export type SocketAddress = { port: number, token: string, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'viewport/socket': 'query',
  'viewport/picture': 'query',
} as const

declare module '$lib/api' {
  interface AppCommands {
    'viewport/socket': { args: null; result: SocketAddress }
    'viewport/picture': { args: PictureArgs; result: ArrayBuffer }
  }
}
