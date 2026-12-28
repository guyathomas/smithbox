import { Job } from '$lib/shell'
import type { Report } from '../../../bindings/ed-maptools/obj'
import { perView } from '../ui/per-view'

/** The export of a view, which goes on while the tool isn't shown. */
class Export {
  confirming = $state(false)
  job = new Job<Report>()
  report = $state.raw<Report>()
  wasCancelled = $state(false)
}
export const exportOf = perView(() => new Export())
