import type { Place } from './FloatingWindow.svelte'

/** One window for all projects: it stays as it is when another one is shown. */
export const gameFileCheck = $state<{ open: boolean; showNotes: boolean; place?: Place }>({
  open: false,
  showNotes: false,
})
