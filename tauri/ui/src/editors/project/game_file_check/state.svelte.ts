import type { ProjectId } from '$lib/api'
import type { Place } from './FloatingWindow.svelte'

/** One window for all projects: it stays as it is when another one is shown. */
export const gameFileCheck = $state<{ open: boolean; showNotes: boolean; place?: Place }>({
  open: false,
  showNotes: false,
})

/** The projects whose files were looked at since the page was loaded. */
export const known = new Set<ProjectId>()
