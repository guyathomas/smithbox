import { t, type MenuItem } from '$lib/kit'
import type { MaterialViewState } from '../../../bindings/ed-material/edit'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const settingKeys = [
  'MaterialEditor_FileList_DisplayFullPath',
  'MaterialEditor_FileList_Modified_Only',
  'MaterialEditor_Properties_Display_Community_Names',
  'MaterialEditor_Properties_Display_Type_Column',
  'MaterialEditor_Textures_Display_Preview',
  'MaterialEditor_Allow_Unmodified_Save',
  'MaterialEditor_Allow_Automatic_Save',
  'MaterialEditor_Live_Preview',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
export interface Switches {
  readonly values: Partial<Pick<Settings, Key>>
  set: (values: Partial<Pick<Settings, Key>>) => void
}

export const onOff = ({ values, set }: Switches, key: Key, text: string, tip = `${text}_TT`): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

export const saveMenu = (settings: Switches): MenuItem[] =>
  (['Allow_Unmodified_Save', 'Allow_Automatic_Save'] as const).map((key) =>
    onOff(settings, `MaterialEditor_${key}`, `EDITOR_Menubar_${key}`),
  )

/** What is done with materials. All but the import and "over" are for the selected one. */
export interface FileActions {
  duplicate: () => void
  rename: () => void
  remove: () => void
  copy: () => void
  paste: () => void
  export: () => void
  import: () => void
}

const act = (key: string, onselect: () => void, isOn: boolean, more: { danger?: boolean; dots?: boolean } = {}) => ({
  label: t(key) + (more.dots ? '...' : ''),
  tip: t(`${key}_TT`),
  disabled: isOn ? false : t('MAT_Tool_No_Material'),
  onselect,
  ...(more.danger ? { danger: true } : {}),
})

export const fileMenu = (hasFile: boolean, actions: FileActions): MenuItem[] => [
  act('MAT_FileList_Action_Duplicate', actions.duplicate, hasFile, { dots: true }),
  act('MAT_FileList_Action_Rename', actions.rename, hasFile, { dots: true }),
  act('MAT_FileList_Action_Delete', actions.remove, hasFile, { dots: true, danger: true }),
  '-',
  act('MAT_Transfer_Copy', actions.copy, hasFile),
  act('MAT_Transfer_Paste', actions.paste, hasFile),
  act('MAT_Transfer_Export', actions.export, hasFile),
  act('MAT_Transfer_Import', actions.import, hasFile),
]

/** The kinds that the file list shows. A material has to be all that are ticked. */
export function kindsMenu(panel: MaterialViewState, show: (kinds: string[]) => void): MenuItem {
  const { kinds, allKinds } = panel
  const toggle = (kind: string) =>
    show(kinds.includes(kind) ? kinds.filter((other) => other !== kind) : [...kinds, kind])
  return {
    label: kinds.length ? t('MAT_Cog_Kinds_Active', kinds.length) : t('MAT_Cog_Kinds'),
    tip: kinds.length
      ? t('MAT_FileList_Kind_Filter_On_TT', kinds.map((kind) => t(`MAT_Kind_${kind}`)).join(', '))
      : t('MAT_FileList_Kind_Filter_Off_TT'),
    items: [
      { label: t('MAT_FileList_Kind_Filter_Clear'), disabled: !kinds.length, onselect: () => show([]) },
      '-',
      ...allKinds.map((kind) => ({
        label: t(`MAT_Kind_${kind}`),
        tip: t(`MAT_Kind_${kind}_TT`),
        checked: kinds.includes(kind),
        onselect: () => toggle(kind),
      })),
    ],
  }
}

export const fileCog = (panel: MaterialViewState, settings: Switches, show: (kinds: string[]) => void): MenuItem[] => [
  onOff(settings, 'MaterialEditor_FileList_DisplayFullPath', 'MAT_Cog_Full_Paths'),
  onOff(
    settings,
    'MaterialEditor_FileList_Modified_Only',
    'MAT_Cog_Modified_Only',
    settings.values.MaterialEditor_FileList_Modified_Only
      ? 'MAT_FileList_Modified_Only_On_TT'
      : 'MAT_FileList_Modified_Only_Off_TT',
  ),
  kindsMenu(panel, show),
]

/** Writes what differs from the game's: of all binders, and of the selected one. */
export function exportMenu(panel: MaterialViewState | undefined, write: (binder: number | null) => void): MenuItem[] {
  const { binder = null, binderName = null } = panel ?? {}
  const all = 'MAT_Transfer_Export_Modified'
  return [
    { label: `${t(all)}...`, tip: t(`${all}_TT`), onselect: () => write(null) },
    ...(binder === null
      ? []
      : [
          {
            label: `${t(`${all}_Binder`, binderName ?? '')}...`,
            tip: t(`${all}_Binder_TT`),
            onselect: () => write(binder),
          },
        ]),
  ]
}
