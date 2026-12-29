import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { copyText } from './shared.svelte'

export const settingKeys = [
  'GparamEditor_File_List_Display_Aliases',
  'GparamEditor_File_List_Truncate_Aliases',
  'GparamEditor_File_List_Display_BB_BND_Files',
  'GparamEditor_Group_List_Display_Descriptions',
  'GparamEditor_Group_List_Display_Empty_Group',
  'GparamEditor_Field_List_Display_Descriptions',
  'GparamEditor_Highlight_Viewport_Fields',
  'GparamEditor_Value_List_Display_Time_Of_Day_Column',
  'GparamEditor_Value_List_Display_Information_Column',
  'GparamEditor_Value_List_Display_Color_Edit_V4',
  'GparamEditor_Color_Edit_Mode',
  'GparamEditor_Allow_Unmodified_Save',
  'GparamEditor_Allow_Automatic_Save',
] as const satisfies readonly (keyof Settings)[]
export type GparamSettings = Partial<Pick<Settings, (typeof settingKeys)[number]>>
type SetSettings = (values: GparamSettings) => void

/** The text of an entry with the one for its tooltip, which has `_TT` at the end unless it is another. */
const item = (key: string, onselect: () => void, more: Partial<MenuItem & object> = {}): MenuItem => ({
  label: t(key),
  tip: t(`${key}_TT`),
  onselect,
  ...more,
})

type Switch = {
  [K in keyof GparamSettings]-?: GparamSettings[K] extends boolean | undefined ? K : never
}[keyof GparamSettings]

const onOff = (
  settings: GparamSettings,
  set: SetSettings,
  key: Switch,
  text: string,
  tip: string,
  enabled = true,
): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: settings[key] ?? false,
  disabled: !enabled,
  onselect: () => set({ [key]: !settings[key] }),
})

export interface FileActions {
  copyAs: () => void
  remove: () => void
}

const removeFile = (panel: GparamPanel, act: FileActions) =>
  item('GPARAM_FileList_Context_Delete_Action', act.remove, {
    danger: true,
    shortcut: undefined,
    disabled: !panel.file?.isInProject,
  })

export const fileCog = (
  settings: GparamSettings,
  set: SetSettings,
  panel: GparamPanel,
  act: FileActions,
): MenuItem[] => [
  removeFile(panel, act),
  '-',
  onOff(
    settings,
    set,
    'GparamEditor_File_List_Display_Aliases',
    'GPARAM_FileList_Alias_Toggle_Show',
    'PREF_GparamEditor_File_List_Display_Aliases_TT',
  ),
  onOff(
    settings,
    set,
    'GparamEditor_File_List_Truncate_Aliases',
    'EDITOR_Alias_Truncate',
    'EDITOR_Alias_Truncate_TT',
    !!settings.GparamEditor_File_List_Display_Aliases,
  ),
  ...(panel.hasBinders
    ? [
        onOff(
          settings,
          set,
          'GparamEditor_File_List_Display_BB_BND_Files',
          'GPARAM_FileList_TargetBnd_Toggle_GPARAMBND',
          'GPARAM_FileList_Cog_Bnd_TT',
        ),
      ]
    : []),
]

export function fileMenu(row: ListRow | undefined, panel: GparamPanel, act: FileActions): MenuItem[] {
  if (!row) return []
  const [, , name = '', path = ''] = row.cells
  // The menu can open before the panel follows the click
  const isShown = panel.file?.row === row.id
  return [
    {
      label: `${t('GPARAM_FileList_Context_Copy_As_Header')}...`,
      tip: t('GPARAM_FileList_Context_Copy_As_Action_TT'),
      onselect: act.copyAs,
    },
    ...(isShown && panel.file?.isInProject ? [removeFile(panel, act)] : []),
    '-',
    item('GPARAM_FileList_Context_Copy_Name_Action', () => copyText(name)),
    item('GPARAM_FileList_Context_Copy_Path_Action', () => copyText(path)),
  ]
}

export interface PartActions {
  /** Opens the dialog with what is missing. */
  add: () => void
  addAll: () => void
  remove: () => void
}

const kinds = {
  Group: { list: 'GPARAM_GroupList_Context', bar: 'GPARAM_Groups' },
  Field: { list: 'GPARAM_FieldList_Context', bar: 'GPARAM_Fields' },
} as const
export type PartKind = keyof typeof kinds

const addPart = (kind: PartKind, canAdd: boolean, act: PartActions): MenuItem => ({
  label: `${t(`${kinds[kind].list}_Add_Header`)}...`,
  shortcut: keyText('Add'),
  disabled: !canAdd,
  onselect: act.add,
})

/** Of a group or a field, and of the empty space. */
export function partMenu(kind: PartKind, row: ListRow | undefined, canAdd: boolean, act: PartActions): MenuItem[] {
  if (!row) return [addPart(kind, canAdd, act)]
  const texts = kinds[kind].list
  const name = kind === 'Field' ? row.cells[3] : row.cells[0]
  return [
    addPart(kind, canAdd, act),
    item(`${texts}_Delete_Action`, act.remove, { danger: true, shortcut: keyText('Delete') }),
    '-',
    item(`${texts}_Copy_Key_Action`, () => copyText(row.cells[1] ?? '')),
    item(`${texts}_Copy_Name_Action`, () => copyText(name ?? '')),
  ]
}

export function partCog(
  kind: PartKind,
  settings: GparamSettings,
  set: SetSettings,
  has: { add: boolean; remove: boolean },
  act: PartActions,
): MenuItem[] {
  const descriptions = `GparamEditor_${kind}_List_Display_Descriptions` as const
  return [
    addPart(kind, has.add, act),
    item(`${kinds[kind].list}_Delete_Action`, act.remove, {
      danger: true,
      shortcut: keyText('Delete'),
      disabled: !has.remove,
    }),
    '-',
    ...(kind === 'Group'
      ? [
          onOff(
            settings,
            set,
            'GparamEditor_Group_List_Display_Empty_Group',
            'GPARAM_GroupList_Empty_Groups_Toggle_Show',
            'PREF_GparamEditor_Group_List_Display_Empty_Group_TT',
          ),
        ]
      : []),
    onOff(settings, set, descriptions, `PREF_${descriptions}`, `PREF_${descriptions}_TT`),
    ...(kind === 'Field'
      ? [
          onOff(
            settings,
            set,
            'GparamEditor_Highlight_Viewport_Fields',
            'PREF_GparamEditor_Highlight_Viewport_Fields',
            'PREF_GparamEditor_Highlight_Viewport_Fields_TT',
          ),
        ]
      : []),
  ]
}

/** In the Edit menu. */
export function partMenubar(kind: PartKind, has: { add: boolean; remove: boolean }, act: PartActions): MenuItem {
  const { bar } = kinds[kind]
  return {
    label: t(`${bar}_Header`),
    items: [
      item(`${bar}_Add_All_Missing`, act.addAll, { disabled: !has.add }),
      item(`${bar}_Delete`, act.remove, { disabled: !has.remove, shortcut: keyText('Delete') }),
    ],
  }
}

export interface ValueActions {
  addFirst: () => void
  duplicate: () => void
  duplicateTo: () => void
  remove: () => void
  copyValue: () => void
}

export function valueMenu(row: ListRow | undefined, act: ValueActions): MenuItem[] {
  if (!row) return []
  const texts = 'GPARAM_ValueList_Context'
  return [
    {
      label: `${t(`${texts}_Duplicate_Header`)}...`,
      tip: t(`${texts}_Dupe_Submit_Action_TT`),
      onselect: act.duplicateTo,
    },
    item(`${texts}_Delete_Action`, act.remove, { danger: true, shortcut: keyText('Delete') }),
    '-',
    item(`${texts}_Copy_ID_Action`, () => copyText(row.cells[1] ?? '')),
    item(`${texts}_Copy_Value_Action`, act.copyValue),
  ]
}

const colorModes = ['GPARAM_ENUM_RGB', 'GPARAM_ENUM_DECIMAL', 'GPARAM_ENUM_HSV']

export function valueCog(
  settings: GparamSettings,
  set: SetSettings,
  hasSelected: boolean,
  act: ValueActions,
): MenuItem[] {
  const shows = (key: Switch, text: string) => onOff(settings, set, key, text, `PREF_${key}_TT`)
  return [
    item('GPARAM_Values_Duplicate', act.duplicate, { shortcut: keyText('Duplicate'), disabled: !hasSelected }),
    item('GPARAM_Values_Delete', act.remove, { danger: true, shortcut: keyText('Delete'), disabled: !hasSelected }),
    '-',
    shows('GparamEditor_Value_List_Display_Time_Of_Day_Column', 'GPARAM_ValueList_TimeOfDay_Column_Toggle_Show'),
    shows('GparamEditor_Value_List_Display_Information_Column', 'GPARAM_ValueList_Info_Column_Toggle_Show'),
    shows('GparamEditor_Value_List_Display_Color_Edit_V4', 'PREF_GparamEditor_Value_List_Display_Color_Edit_V4'),
    {
      label: t('PREF_GparamEditor_Color_Edit_Mode'),
      tip: t('PREF_GparamEditor_Color_Edit_Mode_TT'),
      items: colorModes.map((key, mode) => ({
        label: t(key),
        checked: settings.GparamEditor_Color_Edit_Mode === mode,
        onselect: () => set({ GparamEditor_Color_Edit_Mode: mode }),
      })),
    },
  ]
}

export const valueMenubar = (hasSelected: boolean, act: ValueActions): MenuItem => ({
  label: t('GPARAM_Values_Header'),
  items: [
    item('GPARAM_Values_Duplicate', act.duplicate, { shortcut: keyText('Duplicate'), disabled: !hasSelected }),
    item('GPARAM_Values_Delete', act.remove, { shortcut: keyText('Delete'), disabled: !hasSelected }),
  ],
})

export const saveSettings = (settings: GparamSettings, set: SetSettings): MenuItem[] =>
  (['Allow_Unmodified_Save', 'Allow_Automatic_Save'] as const).map((key) =>
    onOff(settings, set, `GparamEditor_${key}`, `EDITOR_Menubar_${key}`, `EDITOR_Menubar_${key}_TT`),
  )
