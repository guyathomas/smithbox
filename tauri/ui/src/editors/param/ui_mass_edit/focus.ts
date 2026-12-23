/**
 * For what has entries with a button to remove them, which takes the focus with it. The next entry's button gets it then, or
 * the last button, such as the one to add another.
 */
export function keepFocus(box: HTMLElement) {
  let label: string | null = null
  let at = -1
  const buttons = () => [...box.querySelectorAll('button')]
  const alike = () => buttons().filter((button) => button.ariaLabel === label)

  function remember({ target }: FocusEvent) {
    label = (target as Element).ariaLabel
    at = label === null ? -1 : alike().indexOf(target as HTMLButtonElement)
  }
  const observer = new MutationObserver(() => {
    if (at < 0 || document.activeElement !== document.body) return
    const next = alike()
    const button = next[Math.min(at, next.length - 1)] ?? buttons().at(-1)
    button?.focus()
  })

  box.addEventListener('focusin', remember)
  observer.observe(box, { childList: true, subtree: true })
  return () => {
    box.removeEventListener('focusin', remember)
    observer.disconnect()
  }
}
