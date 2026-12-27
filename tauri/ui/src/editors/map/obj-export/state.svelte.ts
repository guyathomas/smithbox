import { Job } from '$lib/shell'
import type { MapObjExportReport } from '../../../bindings/ed-maptools/obj_export'
import { perView } from '../ui/per-view'

/** The export of a view, which goes on while the tool isn't shown. */
class Export {
  job = new Job<MapObjExportReport>()
  report = $state.raw<MapObjExportReport>()
  wasCancelled = $state(false)
}
export const exportOf = perView(() => new Export())
