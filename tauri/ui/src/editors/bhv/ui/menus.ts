/** The menus of the lists, and the Edit menu, which is for what is selected (`BhvStructureEdits.cs`). */
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { BhvInfo } from '../../../bindings/ed-havok/bhv_ui'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import type { Bhv, BhvSettings } from './shared.svelte'

interface More {
  tip?: boolean | string
  disabled?: boolean
  danger?: boolean
  shortcut?: KeybindId
}
/** With `tip` its text is that of the key with `_TT`. */
function item(key: string, onselect: () => unknown, { tip, shortcut, ...more }: More = {}): MenuItem {
  return {
    label: t(key),
    onselect: () => void onselect(),
    ...more,
    ...(tip ? { tip: t(tip === true ? `${key}_TT` : tip) } : {}),
    ...(shortcut ? { shortcut: keyText(shortcut) } : {}),
  }
}

export const onOff = ({ values, set }: BhvSettings, key: keyof BhvSettings['values'], text: string): MenuItem => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

/** Something in a list: its id, which one it is there, and how many there are. */
export interface Entry {
  object: number
  index: number
  count: number
}

/** What every kind has: Duplicate and Delete, both with keys. */
const common = ({ edit, remove }: Bhv, kind: string, entry: Entry | undefined, tip = false): MenuItem[] => [
  item(`BHV_Edit_Duplicate_${kind}`, () => entry && edit({ kind: 'Duplicate', object: entry.object }), {
    tip,
    disabled: !entry,
    shortcut: 'Duplicate',
  }),
  item(`BHV_Edit_Delete_${kind}`, () => entry && remove(entry.object), {
    disabled: !entry,
    danger: true,
    shortcut: 'Delete',
  }),
]

export const stateItems = (bhv: Bhv, file: number, state: Entry | undefined): MenuItem[] => [
  item('BHV_Edit_Add_State', () => bhv.edit({ kind: 'AddState', file }), { tip: true }),
  ...common(bhv, 'State', state, true),
  '-',
  addTransition(bhv, state?.object),
]

export const animationItems = (bhv: Bhv, file: number, animation: Entry | undefined): MenuItem[] => [
  item('BHV_Edit_Add_Animation', () => bhv.edit({ kind: 'AddAnimation', file }), { tip: true }),
  ...common(bhv, 'Animation', animation),
]

export const addTransition = (bhv: Bhv, state: number | undefined): MenuItem =>
  item(
    'BHV_Edit_Add_Transition',
    () => state !== undefined && bhv.edit({ kind: 'AddTransition', state, target: null }),
    { tip: true, disabled: state === undefined },
  )

const addCondition = (bhv: Bhv, transition: number | undefined): MenuItem =>
  item('BHV_Edit_Add_Condition', () => transition !== undefined && bhv.edit({ kind: 'AddCondition', transition }), {
    tip: true,
    disabled: transition === undefined,
  })

/** The game tries the last transition first. */
export const transitionItems = (bhv: Bhv, state: number | undefined, transition: Entry): MenuItem[] => {
  const { object, index, count } = transition
  const tip = 'BHV_Edit_Try_Order_TT'
  return [
    addTransition(bhv, state),
    ...common(bhv, 'Transition', transition),
    '-',
    item('BHV_Edit_Try_Sooner', () => bhv.edit({ kind: 'Move', object, by: 1 }), { tip, disabled: index >= count - 1 }),
    item('BHV_Edit_Try_Later', () => bhv.edit({ kind: 'Move', object, by: -1 }), { tip, disabled: index <= 0 }),
    '-',
    addCondition(bhv, object),
  ]
}

/** The first condition runs first. */
export const conditionItems = (bhv: Bhv, transition: number | undefined, condition: Entry): MenuItem[] => {
  const { object, index, count } = condition
  return [
    addCondition(bhv, transition),
    ...common(bhv, 'Condition', condition),
    '-',
    item('BHV_Edit_Run_Sooner', () => bhv.edit({ kind: 'Move', object, by: -1 }), { disabled: index <= 0 }),
    item('BHV_Edit_Run_Later', () => bhv.edit({ kind: 'Move', object, by: 1 }), { disabled: index >= count - 1 }),
  ]
}

/** For what the Properties window shows. */
export function selectionItems(bhv: Bhv, info: BhvInfo | undefined): MenuItem[] {
  if (!info?.file) return []
  const { target, state, file } = info
  switch (target?.place.kind) {
    case 'Condition':
      return conditionItems(bhv, target.parent, target)
    case 'Transition':
      return transitionItems(bhv, state?.object, target)
    case 'Animation':
      return animationItems(bhv, file.doc, target)
    default:
      return stateItems(bhv, file.doc, target?.place.kind === 'State' ? target : undefined)
  }
}
