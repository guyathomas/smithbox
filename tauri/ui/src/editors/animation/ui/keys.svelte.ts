/** The changes of keys that the timeline, the curves and the Bones tool have in common. */
import { finishEdits, latest, t, type MenuItem } from '$lib/kit'
import { defineShortcuts } from '$lib/shell'
import type { AnimationKeySelection, KeyEase, KeyEdit } from '../../../bindings/ed-animation/keying'
import { item } from '../../hkx/ui/menus'
import { run, type Animations } from './shared.svelte'

/** Where bones are told by their place in the skeleton. */
export const ROOT_MOTION = -2
/** Null is that of the clip. */
const EASES: readonly (KeyEase | null)[] = [null, 'Linear', 'Smooth', 'Hold']

export const easeName = (ease: KeyEase | null, standard: KeyEase): string =>
  ease ? t(`ANIM_Bones_Ease_${ease}`) : t('ANIM_Bones_Ease_Default', t(`ANIM_Bones_Ease_${standard}`))

export const easeChoices = (standard: KeyEase) =>
  EASES.map((ease) => ({ value: ease ?? '', label: easeName(ease, standard) }))

export function useKeys({ api, ...rest }: Pick<Animations, 'api'> & { selected: () => number | undefined }) {
  /** One step. Nothing without a clip. */
  function edit(edit: KeyEdit, clip = rest.selected()): Promise<unknown> {
    return clip === undefined ? Promise.resolve() : api.call('animation/keys/edit', { clip, edit })
  }
  const waiting = latest((clip: number, edit: KeyEdit) => api.call('animation/keys/live', { clip, edit }))
  const copy = () => {
    const clip = rest.selected()
    if (clip !== undefined) run(api.call('animation/keys/copy', { clip }))
  }
  return {
    edit,
    copy,
    /** What is shown while something is dragged. End it with `edit` or `cancel` after `clear`. */
    live: (clip: number, edit: KeyEdit) => waiting.call(clip, edit),
    clear: () => waiting.clear(),
    cancel: () => {
      waiting.clear()
      return api.call('live/cancel', { editor: 'animation', view: 0 })
    },
    /** For the keys that are selected in the timeline. */
    menu: (
      { count, ease, default: standard }: AnimationKeySelection,
      heading = t('ANIM_Timeline_Selected_Keys', count),
    ): MenuItem[] => [
      { heading },
      {
        label: t('ANIM_Timeline_Keys_Ease'),
        tip: t('ANIM_Bones_Key_Ease_TT'),
        items: EASES.map((own) => ({
          label: easeName(own, standard),
          checked: ease !== null && ease.own === own,
          onselect: () => run(edit({ kind: 'EaseSelected', ease: own })),
        })),
      },
      item('ANIM_Timeline_Keys_Copy', copy, { shortcut: 'Copy' }),
      item('ANIM_Timeline_Keys_Delete', () => run(edit({ kind: 'DeleteSelected' })), { shortcut: 'Delete' }),
    ],
  }
}

/** The keys that work anywhere in the editor. */
export function defineKeyShortcuts(animations: Animations) {
  const { api, shared } = animations
  const { clock } = shared
  const clip = () => animations.selected?.id
  const { edit } = useKeys({ api, selected: clip })

  /** What the Bones tool shows as a key of a frame. */
  async function apply(frame: number) {
    finishEdits()
    const [id, at] = [clip(), clock.frame]
    if (id === undefined) return
    const [bone] = await api.call('animation/bones/selected')
    const typed = shared.bones.offset
    const isShown = typed?.of === offsetOf(id, bone, at)
    const offset = isShown ? typed : await api.call('animation/bones/at', { clip: id, frame: at })
    if (offset) await edit({ kind: 'Set', frame, turn: offset.turn, move: offset.move }, id)
  }
  const zero = (frame: number) => edit({ kind: 'Zero', frame })
  const context = 'animation'
  const frames = { First: () => 0, Current: () => clock.frame, Last: () => clock.last }
  defineShortcuts([
    ...(['First', 'Current', 'Last'] as const).flatMap((where) => [
      { id: `AnimationEditor_Zero_Key_${where}_Frame` as const, context, run: (): void => run(zero(frames[where]())) },
      {
        id: `AnimationEditor_Apply_Key_${where}_Frame` as const,
        context,
        run: (): void => run(apply(frames[where]())),
      },
    ]),
    { id: 'AnimationEditor_Copy_Pose', context, run: () => copyOffsets(animations, true) },
    {
      id: 'AnimationEditor_Paste_Offsets',
      context,
      run: () => run(edit({ kind: 'PasteOffsets', frame: clock.frame })),
    },
  ])
}

/** What a typed offset is for. */
export const offsetOf = (clip: number, bone: number | undefined, frame: number) => `${clip}/${bone}/${frame}`

/** Of the selected bones, or of all that have keys. */
export function copyOffsets({ api, shared, selected }: Animations, pose: boolean) {
  if (selected) run(api.call('animation/offsets/copy', { clip: selected.id, frame: shared.clock.frame, pose }))
}
export type Keys = ReturnType<typeof useKeys>
