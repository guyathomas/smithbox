import { defineParts } from '$lib/props'
import { definePanels } from '$lib/shell'

defineParts({ 'param/color': () => import('./Color.svelte') })

/** The graph and the dialogs are in the panels of the rows and the fields. */
export default definePanels({})
