/**
 * The time axis with rows of bars and marks that the Time Act, Animation and Cutscene editors share
 * (tauri/docs/architecture/ui.md). `timeline.html` shows it as each of them uses it.
 */
import './timeline.css'

export { default as Timeline } from './Timeline.svelte'
export { clampGroup, packLanes, roundEven, type Axis, type Span } from './axis'
export type {
  Band,
  Bar,
  Before,
  Drag,
  Dragged,
  Hit,
  ItemId,
  Mark,
  Modifiers,
  Picked,
  Pin,
  Row,
  TimelineActions,
  TimelineProps,
  TimelineWindow,
} from './types'
