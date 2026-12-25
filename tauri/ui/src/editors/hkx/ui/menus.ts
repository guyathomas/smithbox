/** What the menus of the lists have in common. */
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import type { HavokSettings } from './shared.svelte'

interface More {
  /** Instead of that of the key. */
  label?: string
  tip?: string | undefined
  /** Why it can't be done now. */
  disabled?: boolean | string
  danger?: boolean
  shortcut?: KeybindId
}

export const item = (key: string, onselect: () => unknown, { shortcut, ...more }: More = {}): MenuItem => ({
  label: t(key),
  onselect: () => void onselect(),
  ...more,
  ...(shortcut ? { shortcut: keyText(shortcut) } : {}),
})

type OnOff = Exclude<keyof HavokSettings['values'], 'HavokEditor_FileList_Collision_Type_Filter'>

export const onOff = ({ values, set }: HavokSettings, key: OnOff, text: string): MenuItem => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

const TYPES = ['All', 'Low', 'High', 'Fall'] as const
export const collisionTypes = ({ values, set }: HavokSettings): MenuItem => ({
  label: t('HAVOK_Cog_Collision_Type'),
  tip: t('HAVOK_Cog_Collision_Type_TT'),
  items: TYPES.map((type, index) => ({
    label: t(`HAVOK_FileView_FilePath_Collision_Type_Filter_${type}`),
    checked: (values.HavokEditor_FileList_Collision_Type_Filter ?? 0) === index,
    onselect: () => set({ HavokEditor_FileList_Collision_Type_Filter: index }),
  })),
})

/** In the Properties window. */
export const propertiesCog = (settings: HavokSettings): MenuItem[] => [
  onOff(settings, 'HavokEditor_Properties_Display_Community_Names', 'HAVOK_Cog_Community_Names'),
  onOff(settings, 'HavokEditor_Properties_Display_Type_Column', 'HAVOK_Cog_Type_Column'),
  onOff(settings, 'HavokEditor_Properties_Display_Raw_Data_Fields', 'HAVOK_Cog_Raw_Data'),
  onOff(settings, 'HavokEditor_Properties_Display_Property_Bags', 'HAVOK_Cog_Property_Bags'),
  onOff(settings, 'HavokEditor_Properties_Auto_Open_Tree', 'HAVOK_Cog_Tree_Auto_Open'),
]

/** In the File menu. */
export const saveSettings = (settings: HavokSettings, editor: 'HavokEditor' | 'BehaviorEditor'): MenuItem[] => [
  onOff(settings, `${editor}_Allow_Unmodified_Save`, 'EDITOR_Menubar_Allow_Unmodified_Save'),
  onOff(settings, `${editor}_Allow_Automatic_Save`, 'EDITOR_Menubar_Allow_Automatic_Save'),
]

export interface FileActions {
  copy: () => void
  paste: () => void
  remove: () => void
  jump: () => void
}

interface Now {
  /** Whether a file is selected. */
  hasFile: boolean
  /** Null for a binder; else why it can't be changed. */
  fixed: string | null
  canPaste: boolean
}

export function editItems(actions: FileActions, { hasFile, fixed, canPaste }: Now): MenuItem[] {
  const none = hasFile ? false : t('HAVOK_UI_No_File_Selected')
  const tip = (what: string) => t(`HAVOK_UI_${what}_TT`)
  return [
    item('HAVOK_FileView_ContextAction_Copy', actions.copy, { tip: tip('Copy'), disabled: none, shortcut: 'Copy' }),
    item('HAVOK_FileView_ContextAction_Paste', actions.paste, {
      tip: tip('Paste'),
      disabled: fixed ?? (canPaste ? false : t('HAVOK_UI_Nothing_Copied')),
      shortcut: 'Paste',
    }),
    item('HAVOK_FileView_ContextAction_Delete', actions.remove, {
      tip: tip('Delete'),
      disabled: none || (fixed ?? false),
      danger: true,
      shortcut: 'Delete',
    }),
  ]
}
