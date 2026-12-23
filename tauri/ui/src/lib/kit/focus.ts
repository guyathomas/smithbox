/** What the shell's shortcuts have to know about the focus (architecture/ui.md §10). */

/** Whether typing goes into this element, so that no shortcut may act. */
export function isTextEntry(element: Element | null | undefined): boolean {
  if (element instanceof HTMLInputElement) {
    return !['button', 'checkbox', 'color', 'file', 'radio', 'range', 'reset', 'submit'].includes(element.type)
  }
  return element instanceof HTMLTextAreaElement || (element instanceof HTMLElement && element.isContentEditable)
}

/** A dialog is open, which blocks the shortcuts of what is behind it. */
export const isDialogOpen = (): boolean => document.querySelector('dialog:modal') !== null

/** Leaves a field. The focus goes to the list or dialog around it, so that the keyboard goes on working there. */
export function leaveField(field: HTMLElement) {
  const home = field.parentElement?.closest<HTMLElement>('[data-focus-home]')
  if (home) home.focus({ preventScroll: true })
  // Also when the focus couldn't be moved
  field.blur()
}

let nextId = 1
export const newId = (what: string) => `kit-${what}-${nextId++}`
