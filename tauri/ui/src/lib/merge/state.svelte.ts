import { Job } from '$lib/shell'
import type { MergeFilter } from './types'

/** What the user chose for the merge of one view. An editor keeps one as long as the view is there. */
export class MergeForm {
  /** The guid of a project. */
  project = $state('')
  folder = $state('')
  file = $state('')
  transfer = $state('')
  readonly analysing = new Job()
  /** The file whose changes are shown. */
  group = $state<number>()
  filter = $state<MergeFilter>('All')
  /** What the last merge did, until there is another plan. */
  messages = $state.raw<string[]>([])
  /** Goes up when Rust has something new to say about the plan. */
  round = $state(0)
}
