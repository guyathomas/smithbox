/**
 * The script editor and the box for longer text (tauri/docs/architecture/ui.md). `code-editor.html` shows them both. Texts,
 * colours and sizes come from the kit, so the page has to have called `startKit()`.
 */
export { default as CodeEditor } from './CodeEditor.svelte'
export { default as CodeTextBox } from './CodeTextBox.svelte'

export { html } from './html'
export { lua } from './lua'
export { flushCodeEditors, pendingCodeEdits } from './registry'
export type * from './types'
