import { perView } from '../../map/ui/per-view'
import type { Layer } from '../../../bindings/ed-maptools/world'
import type { Point, Tool } from './geometry'

/** Keep the map and editing choices when the panel is hidden, independently in each view. */
class WorldSettings {
  source = $state('M00')
  editing = $state(false)
  selected = $state<string[]>([])
  focused = $state<number>()
  value = $state(255)
  layer = $state<Layer>('Weather')
  tool = $state<Tool>('Brush')
  zoom = $state(0)
  pan = $state<Point>([0, 0])
}
export const stateOf = perView(() => new WorldSettings())
