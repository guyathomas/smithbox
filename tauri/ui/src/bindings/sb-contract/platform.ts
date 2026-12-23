// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type FileFilter = { name: string, 
/**
 * Without the dot.
 */
extensions: Array<string>, };

export type MessageOptions = { title?: string, text: string, 
/**
 * The buttons, when they aren't OK and Cancel.
 */
accept?: string, cancel?: string, };

export type PickOptions = { title?: string, filters?: Array<FileFilter>, 
/**
 * The folder to begin in.
 */
folder?: string, 
/**
 * A name for this kind of choice: the dialog begins where it was left the last time, before `folder`.
 */
place?: string, 
/**
 * The suggested name of a file to save.
 */
fileName?: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'platform/pick-file': 'task',
  'platform/pick-files': 'task',
  'platform/pick-folder': 'task',
  'platform/pick-save-path': 'task',
  'platform/open-folder': 'task',
  'platform/reveal-file': 'task',
  'platform/open-link': 'task',
  'platform/message': 'task',
  'platform/confirm': 'task',
  'platform/read-clipboard': 'task',
  'platform/write-clipboard': 'task',
} as const

declare module '$lib/api' {
  interface AppTasks {
    'platform/pick-file': { args: PickOptions; result: string | null }
    'platform/pick-files': { args: PickOptions; result: Array<string> | null }
    'platform/pick-folder': { args: PickOptions; result: string | null }
    'platform/pick-save-path': { args: PickOptions; result: string | null }
    'platform/open-folder': { args: string; result: null }
    'platform/reveal-file': { args: string; result: null }
    'platform/open-link': { args: string; result: null }
    'platform/message': { args: MessageOptions; result: null }
    'platform/confirm': { args: MessageOptions; result: boolean }
    'platform/read-clipboard': { args: null; result: string }
    'platform/write-clipboard': { args: string; result: null }
  }
}
