/** Enter in a field starts what the tool does. For `onkeydowncapture` around the fields, as they are left by it. */
export const onEnter = (start: () => void) => (event: KeyboardEvent) => {
  // An input method takes Enter for what it has suggested
  if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229) return
  event.preventDefault()
  start()
}
