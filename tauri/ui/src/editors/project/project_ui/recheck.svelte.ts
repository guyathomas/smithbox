/** Counts how often the user came back to the window: he may have moved a folder or connected a drive meanwhile. */
export function recheck(): { readonly value: number } {
  let round = $state(0)
  $effect(() => {
    const again = () => void round++
    addEventListener('focus', again)
    return () => removeEventListener('focus', again)
  })
  return {
    get value() {
      return round
    },
  }
}
