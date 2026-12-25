import { resource, type ProjectApi, type ProjectId } from '$lib/api'
import { afterSelecting } from '$lib/kit'
import { Job, openPanel } from '$lib/shell'
import type { BehaviorContents, BehaviorForm, BehaviorSelected } from '../../../bindings/ed-havok/behavior_ui'
import type { CheckedBehaviorScript } from '../../../bindings/ed-havok/scripts'
import { copyText, run, useHavok } from '../../hkx/ui/shared.svelte'

/** Arguments of the lists. */
export type AnimationSort = 'File' | 'Name' | 'AnimationID' | 'State'
export type EventFilter = 'All' | 'Used' | 'Unused' | 'Duplicates' | 'NamedByScript' | 'NotNamedByScript'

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
  /** The file, with its state, that was compared last. */
  compared: string | undefined
  readonly animations = new Job()
  /** The dialog that is open. */
  form = $state.raw<BehaviorForm | null>(null)
  readonly edits = new Job()
  /** Reads the scripts that go with the file. */
  readonly scripts = new Job()
  /** The file whose scripts are being read. */
  unread: number | null = null
  readonly checking = new Job<CheckedBehaviorScript>()
  /** The last check of a script. */
  checked = $state.raw<CheckedBehaviorScript | null>(null)
  /** The Script window takes typing. It only reads at first. */
  isEditing = $state(false)
  /** The last jump that the Script window followed. */
  followed: number | undefined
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

/**
 * Compares the file with the game's, for the colours and the Changes tool: after an edit again, once no other comes for half a
 * second. Call it while the component is made.
 */
export function useComparison({ api, of, info, options }: Behavior) {
  const shown = $derived(info.value)
  const wanted = $derived(shown && shown.uncompared !== null ? `${shown.doc}/${shown.uncompared}` : undefined)
  $effect(() => {
    if (!wanted || wanted === options.compared) return
    const isFirst = options.compared?.split('/')[0] !== wanted.split('/')[0]
    const timer = setTimeout(
      () => {
        // Several panels need it
        if (options.compared === wanted) return
        options.compared = wanted
        void options.changes.run((more) => api.startTask('behavior/changes/load', of, more))
      },
      isFirst ? 0 : 500,
    )
    return () => clearTimeout(timer)
  })
}

/** The scripts that go with the behavior, which are read when they weren't yet. Call it while the component is made. */
export function useScripts({ api, havok, of, options }: Pick<Behavior, 'api' | 'havok' | 'of' | 'options'>) {
  const scripts = resource(() => api.call('behavior/scripts', of), {
    outdated: (event) =>
      havok.isMine(event) ||
      ((event.kind === 'files-changed' || event.kind === 'doc-changed') && event.project === api.id),
  })
  $effect(() => {
    if (!scripts.value) return
    const { unread } = scripts.value
    // Several panels ask for them. A failure isn't tried again and again
    if (unread === options.unread) return
    options.unread = unread
    if (unread !== null) {
      void options.scripts.run((more) => api.startTask('behavior/scripts/load', { ...of, again: false }, more))
    }
  })
  return scripts
}

/** Opens the Script window at a line, from 0, of a script. */
export function showScript({ api, of }: Pick<Behavior, 'api' | 'of'>, path: string, line: number) {
  run(api.call('behavior/script/show', { ...of, path, line, from: null }))
  openPanel('behavior/script', { ...of, focus: true })
}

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
