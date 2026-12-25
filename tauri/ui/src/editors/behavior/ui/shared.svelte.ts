import { resource, type ProjectApi, type ProjectId } from '$lib/api'
import { afterSelecting } from '$lib/kit'
import { Job } from '$lib/shell'
import type { BehaviorContents, BehaviorForm, BehaviorSelected } from '../../../bindings/ed-havok/behavior_ui'
import { copyText, run, useHavok } from '../../hkx/ui/shared.svelte'

/** Arguments of the lists. */
export type AnimationSort = 'File' | 'Name' | 'AnimationID' | 'State'
export type EventFilter = 'All' | 'Used' | 'Unused' | 'Duplicates'

export const CONTENTS = [
  { id: 'Outline', label: 'HAVOK_BehaviorView_Tab_Outline', tip: 'HAVOK_BehaviorCategory_Outline_TT' },
  { id: 'Animations', label: 'HAVOK_BehaviorView_Tab_Animations', tip: 'HAVOK_BehaviorCategory_Animations_TT' },
  {
    id: 'StateMachines',
    label: 'HAVOK_BehaviorView_Tab_State_Machines',
    tip: 'HAVOK_BehaviorCategory_State_Machines_TT',
  },
  { id: 'Selectors', label: 'HAVOK_BehaviorView_Tab_Anim_Selectors', tip: 'HAVOK_BehaviorCategory_Selectors_TT' },
  { id: 'Clips', label: 'HAVOK_BehaviorView_Tab_Clip_Generators', tip: 'HAVOK_BehaviorCategory_Clips_TT' },
  { id: 'Variables', label: 'HAVOK_BehaviorView_Tab_Variables', tip: 'HAVOK_BehaviorCategory_Variables_TT' },
  { id: 'Events', label: 'HAVOK_BehaviorView_Tab_Events', tip: 'HAVOK_BehaviorCategory_Events_TT' },
  { id: 'Modifiers', label: 'HAVOK_BehaviorView_Tab_Modifiers', tip: 'HAVOK_BehaviorCategory_Modifiers_TT' },
  { id: 'Objects', label: 'HAVOK_BehaviorView_Tab_Objects', tip: 'HAVOK_BehaviorCategory_Objects_TT' },
] as const satisfies readonly { id: BehaviorContents; label: string; tip: string }[]

/** What the lists of a view show, which stays when another list is chosen. */
class Options {
  search = $state.raw({ text: '', exact: false })
  sort = $state<AnimationSort>('File')
  isMissing = $state(false)
  events = $state<EventFilter>('All')
  /** Null for all classes. */
  modifiers = $state<string | null>(null)
  /** Compares the file with the game's. */
  readonly changes = new Job()
  readonly animations = new Job()
  /** The dialog that is open. */
  form = $state.raw<BehaviorForm | null>(null)
  readonly edits = new Job()
  /** A paste right after a copy waits for it. */
  copying: Promise<unknown> = Promise.resolve()
}

const options = new Map<ProjectId, Map<number, Options>>()
function optionsOf(project: ProjectId, view: number): Options {
  const known = options.get(project) ?? new Map<number, Options>()
  options.set(project, known)
  const one = known.get(view) ?? new Options()
  known.set(view, one)
  return one
}

/** What each panel needs of the behavior that a view shows. Call it while the component is made. */
export function useBehavior() {
  const havok = useHavok()
  const { api, view } = havok
  const of = { view: view.view }
  const info = resource(() => api.call('behavior/view/info', of), {
    outdated: (event, value) =>
      havok.isMine(event) ||
      (event.kind === 'files-changed' && event.project === api.id) ||
      (event.kind === 'doc-changed' && event.project === api.id && !!value && event.docs.includes(value.doc)),
  })
  return { api, havok, of, info, options: optionsOf(api.id, view.view) }
}
export type Behavior = ReturnType<typeof useBehavior>

/** For what is selected, also when that was clicked just now. */
export const doSelected = (
  { api, of }: { api: ProjectApi; of: { view: number } },
  act: (selected: BehaviorSelected) => unknown,
) =>
  afterSelecting(async () => {
    const selected = await api.call('behavior/view/selected', of)
    if (selected) await act(selected)
  })
export const withSelected = (...args: Parameters<typeof doSelected>) => run(doSelected(...args))

export { copyText, run }
