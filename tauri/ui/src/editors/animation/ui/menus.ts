/** The menus of the lists. */
import { t, type MenuItem } from '$lib/kit'
import { item } from '../../hkx/ui/menus'
import type { AnimationSettings } from './shared.svelte'

type Key = Exclude<keyof AnimationSettings['values'], 'Interface_AnimationEditor_Curves_Channels'>

export const onOff = ({ values, set }: AnimationSettings, key: Key, text: string, tip = `${text}_TT`): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

const aliases = (settings: AnimationSettings, list: 'Characters' | 'Clips'): MenuItem[] => [
  onOff(settings, `Interface_AnimationEditor_${list}_Display_Aliases`, 'EDITOR_Alias_Display'),
  onOff(settings, `Interface_AnimationEditor_${list}_Truncate_Aliases`, 'EDITOR_Alias_Truncate'),
]

export const modelsCog = (settings: AnimationSettings, goToOpen: (() => void) | undefined): MenuItem[] => [
  item('ANIM_Characters_Go_To_Open', () => goToOpen?.(), {
    tip: t('ANIM_Characters_Go_To_Open_TT'),
    disabled: !goToOpen,
  }),
  '-',
  ...aliases(settings, 'Characters'),
]

export interface ClipActions {
  duplicate: () => void
  rename: () => void
  remove: () => void
  openTimeAct: () => void
}

interface OfMenu {
  hasTimeAct: boolean
}

/** What can be done with the selected clip. */
export function clipMenu(clip: OfMenu | undefined, act: ClipActions): MenuItem[] {
  const disabled = !clip
  return [
    item('ANIM_Clips_Duplicate', act.duplicate, { shortcut: 'Duplicate', tip: t('ANIM_Clips_Duplicate_TT'), disabled }),
    item('ANIM_Clips_Rename', act.rename, { tip: t('ANIM_Clips_Rename_TT'), disabled }),
    item('ANIM_Clips_Delete', act.remove, { shortcut: 'Delete', tip: t('ANIM_Clips_Delete_TT'), disabled }),
    '-',
    item('ANIM_Open_Time_Act', act.openTimeAct, {
      tip: t('ANIM_Open_Time_Act_TT'),
      disabled: clip && !clip.hasTimeAct ? t('ANIM_Open_Time_Act_No_Entry') : disabled,
    }),
  ]
}

export const usedOnlyTip = (knowsUse: boolean) =>
  knowsUse ? 'ANIM_Clips_Used_Only_TT' : 'ANIM_Clips_Used_Only_Unknown'

export function clipsCog(
  settings: AnimationSettings,
  clip: OfMenu | undefined,
  knowsUse: boolean,
  act: ClipActions & { openAll: (open: boolean) => void },
): MenuItem[] {
  const disabled = !settings.values.Interface_AnimationEditor_Clips_Group_By_Category
  return [
    ...clipMenu(clip, act),
    '-',
    {
      label: t('ANIM_Clips_List_Menu'),
      items: [
        onOff(settings, 'Interface_AnimationEditor_Clips_Used_Only', 'ANIM_Clips_Used_Only', usedOnlyTip(knowsUse)),
        onOff(settings, 'Interface_AnimationEditor_Clips_Group_By_Category', 'ANIM_Clips_Group_By_Category'),
        item('ANIM_Clips_Expand_All', () => act.openAll(true), { disabled }),
        item('ANIM_Clips_Collapse_All', () => act.openAll(false), { disabled }),
        '-',
        ...aliases(settings, 'Clips'),
      ],
    },
  ]
}
