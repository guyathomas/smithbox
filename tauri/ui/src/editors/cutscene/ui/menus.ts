import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { CutsceneMenu, CutscenePanel, CutsceneNaming } from '../../../bindings/ed-cutscene/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'

/** Those that menus change. */
export const settingKeys = [
  'CutsceneEditor_List_Display_Aliases',
  'CutsceneEditor_List_Truncate_Aliases',
  'CutsceneEditor_Look_Through_Camera',
  'CutsceneEditor_Camera_Forward_Axis',
  'CutsceneEditor_Camera_Up_Axis',
  'CutsceneEditor_Camera_Fov_Is_Horizontal',
  'CutsceneEditor_Load_Map',
  'CutsceneEditor_Map_Load_Assets',
  'CutsceneEditor_Map_Load_Characters',
  'CutsceneEditor_Loop',
  'CutsceneEditor_Continue_To_Next_Cut',
  'CutsceneEditor_Playback_Speed',
  'CutsceneEditor_Properties_Display_Community_Names',
  'CutsceneEditor_Diagnostics_Log',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
type Switch = { [K in Key]: Settings[K] extends boolean ? K : never }[Key]
export interface Switches {
  readonly values: Partial<Pick<Settings, Key>>
  set: (values: Partial<Pick<Settings, Key>>) => void
}

export const onOff = (
  { values, set }: Switches,
  key: Switch,
  text: string,
  tip = `${text}_TT`,
  disabled = false,
): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  disabled,
  onselect: () => set({ [key]: !values[key] }),
})

const AXES = ['+X', '-X', '+Y', '-Y', '+Z', '-Z']

function axis({ values, set }: Switches, key: 'CutsceneEditor_Camera_Forward_Axis' | 'CutsceneEditor_Camera_Up_Axis') {
  const now = values[key] ?? 0
  const text = key === 'CutsceneEditor_Camera_Forward_Axis' ? 'CUTSCENE_Menu_Forward_Axis' : 'CUTSCENE_Menu_Up_Axis'
  return {
    label: t(text),
    tip: t('CUTSCENE_Menu_Axes_TT'),
    items: AXES.map((label, index) => ({ label, checked: index === now, onselect: () => set({ [key]: index }) })),
  } satisfies MenuItem
}

/** Looking through the camera, the axes of its bone and how its field of view is read. */
export const cameraMenu = (settings: Switches): MenuItem[] => [
  onOff(settings, 'CutsceneEditor_Look_Through_Camera', 'CUTSCENE_Menu_Look_Through'),
  '-',
  axis(settings, 'CutsceneEditor_Camera_Forward_Axis'),
  axis(settings, 'CutsceneEditor_Camera_Up_Axis'),
  onOff(settings, 'CutsceneEditor_Camera_Fov_Is_Horizontal', 'CUTSCENE_Menu_Fov_Horizontal'),
]

const mapMenu = (settings: Switches): MenuItem[] => {
  const isOff = !settings.values.CutsceneEditor_Load_Map
  const text = 'CUTSCENE_FiltersTool_Map'
  return [
    onOff(settings, 'CutsceneEditor_Load_Map', text),
    onOff(settings, 'CutsceneEditor_Map_Load_Assets', `${text}_Assets`, undefined, isOff),
    onOff(settings, 'CutsceneEditor_Map_Load_Characters', `${text}_Characters`, undefined, isOff),
  ]
}

export const viewMenu = (settings: Switches, canLog: boolean, log: () => void): MenuItem[] => [
  onOff(settings, 'CutsceneEditor_Diagnostics_Log', 'CUTSCENE_Menu_Diagnostics'),
  { label: t('CUTSCENE_Menu_Log_Cut'), tip: t('CUTSCENE_Menu_Log_Cut_TT'), disabled: !canLog, onselect: log },
]

/** What the list does with a cutscene or a cut. */
export interface ListActions {
  ask: (naming: CutsceneNaming, cutscene: number, cut?: number) => void
  copyFile: (cutscene: number) => void
  pasteFile: () => void
  deleteFile: (cutscene: number) => void
  copyName: (name: string) => void
  copyCut: (cutscene: number, cut: number) => void
  pasteCut: (cutscene: number, cut: number) => void
  deleteCut: (cutscene: number, cut: number) => void
  changeLength: (cutscene: number, cut: number) => void
}

const refused = (reason: string | null | undefined) => reason ?? false

/** The two ways to a new cutscene, beside the selected one or the first. */
export const newFiles = (panel: CutscenePanel, act: ListActions): MenuItem[] => {
  const beside = panel.beside
  const ask = (naming: CutsceneNaming) => () => beside !== null && act.ask(naming, beside)
  return [
    {
      label: t('CUTSCENE_File_New'),
      tip: t('CUTSCENE_Menu_New_TT'),
      disabled: beside === null,
      onselect: ask('NewFile'),
    },
    {
      label: t('CUTSCENE_File_New_Starter'),
      tip: t('CUTSCENE_File_New_Starter_TT'),
      disabled: beside === null,
      onselect: ask('StarterFile'),
    },
  ]
}

/** `menu` comes with the first answer after the cutscene is selected, which the menu itself does. */
export function fileMenu(
  cutscene: { doc: number; name: string },
  panel: CutscenePanel,
  menu: CutsceneMenu | undefined,
  act: ListActions,
): MenuItem[] {
  const { doc, name } = cutscene
  return [
    { label: t('CUTSCENE_File_New'), tip: t('CUTSCENE_File_New_TT2'), onselect: () => act.ask('NewFile', doc) },
    {
      label: t('CUTSCENE_File_New_Starter'),
      tip: t('CUTSCENE_File_New_Starter_TT'),
      onselect: () => act.ask('StarterFile', doc),
    },
    {
      label: t('CUTSCENE_File_Rename'),
      tip: menu?.renameRefusal ? undefined : t('CUTSCENE_File_Rename_TT'),
      disabled: refused(menu?.renameRefusal),
      onselect: () => act.ask('RenameFile', doc),
    },
    {
      label: t('CUTSCENE_File_Delete'),
      tip: menu?.deleteHelp,
      shortcut: keyText('Delete'),
      disabled: !!menu?.deleteRefusal,
      danger: true,
      onselect: () => act.deleteFile(doc),
    },
    '-',
    {
      label: t('CUTSCENE_File_Copy'),
      tip: t('CUTSCENE_File_Copy_TT'),
      shortcut: keyText('Copy'),
      onselect: () => act.copyFile(doc),
    },
    {
      label: t('CUTSCENE_File_Paste'),
      tip: panel.copiedFile ? t('CUTSCENE_File_Paste_TT', panel.copiedFile.name) : t('CUTSCENE_File_Paste_None_TT'),
      shortcut: keyText('Paste'),
      disabled: !panel.copiedFile,
      onselect: act.pasteFile,
    },
    '-',
    { label: t('CUTSCENE_File_Copy_Name'), onselect: () => act.copyName(name) },
  ]
}

export function cutMenu(
  cutscene: number,
  cut: number,
  panel: CutscenePanel,
  menu: CutsceneMenu | undefined,
  act: ListActions,
): MenuItem[] {
  const ask = (label: string, naming: CutsceneNaming): MenuItem => ({
    label: t(label),
    tip: t(`${label}_TT`),
    onselect: () => act.ask(naming, cutscene, cut),
  })
  const copied = panel.copiedCut
  return [
    ask('CUTSCENE_Cut_Add', 'NewCut'),
    ask('CUTSCENE_Cut_Add_Starter', 'StarterCut'),
    ask('CUTSCENE_Cut_Rename', 'RenameCut'),
    {
      label: t('CUTSCENE_Length_Change'),
      tip: t('CUTSCENE_Length_Change_TT'),
      onselect: () => act.changeLength(cutscene, cut),
    },
    {
      label: t('CUTSCENE_Cut_Delete'),
      tip: menu?.cutDeleteRefusal ? undefined : t('CUTSCENE_Cut_Delete_TT'),
      shortcut: keyText('Delete'),
      disabled: refused(menu?.cutDeleteRefusal),
      danger: true,
      onselect: () => act.deleteCut(cutscene, cut),
    },
    '-',
    {
      label: t('CUTSCENE_Cut_Copy'),
      tip: t('CUTSCENE_Cut_Copy_TT'),
      shortcut: keyText('Copy'),
      onselect: () => act.copyCut(cutscene, cut),
    },
    {
      label: t('CUTSCENE_Cut_Paste'),
      tip: copied ? t('CUTSCENE_Cut_Paste_TT', copied.cut, copied.cutscene) : t('CUTSCENE_Cut_Paste_None_TT'),
      shortcut: keyText('Paste'),
      disabled: !copied,
      onselect: () => act.pasteCut(cutscene, cut),
    },
  ]
}

export const listCog = (settings: Switches): MenuItem[] => [
  '-',
  onOff(settings, 'CutsceneEditor_List_Display_Aliases', 'EDITOR_Alias_Display'),
  onOff(
    settings,
    'CutsceneEditor_List_Truncate_Aliases',
    'EDITOR_Alias_Truncate',
    undefined,
    !settings.values.CutsceneEditor_List_Display_Aliases,
  ),
  '-',
  { label: t('CUTSCENE_List_Map'), items: mapMenu(settings) },
]

export const timelineCog = (settings: Switches, canAdd: boolean, add: () => void): MenuItem[] => [
  {
    label: t('CUTSCENE_FiltersTool_Playback_Header'),
    items: [
      onOff(settings, 'CutsceneEditor_Loop', 'CUTSCENE_Timeline_Loop'),
      onOff(settings, 'CutsceneEditor_Continue_To_Next_Cut', 'CUTSCENE_Timeline_Next_Cut'),
      {
        label: t('CUTSCENE_Timeline_Reset_Speed'),
        tip: t('CUTSCENE_Timeline_Reset_Speed_TT'),
        disabled: settings.values.CutsceneEditor_Playback_Speed === 1,
        onselect: () => settings.set({ CutsceneEditor_Playback_Speed: 1 }),
      },
    ],
  },
  { label: t('CUTSCENE_Menu_Camera'), items: cameraMenu(settings) },
  '-',
  {
    label: t('CUTSCENE_Timeline_Add_Event'),
    tip: t('CUTSCENE_Timeline_Add_Event_TT'),
    disabled: !canAdd,
    onselect: add,
  },
]

export function propertiesCog(settings: Switches, canDeselect: boolean, deselect: () => void): MenuItem[] {
  const key = 'CutsceneEditor_Properties_Display_Community_Names'
  const name = (kind: 'Internal' | 'Community', on: boolean): MenuItem => ({
    label: t(`CUTSCENE_Properties_Community_Names_${kind}`),
    tip: t(`CUTSCENE_Properties_Name_Display_${kind}_TT`),
    checked: (settings.values[key] ?? false) === on,
    onselect: () => settings.set({ [key]: on }),
  })
  return [
    {
      label: t('CUTSCENE_Properties_Deselect'),
      tip: t('CUTSCENE_Properties_Deselect_TT'),
      disabled: !canDeselect,
      onselect: deselect,
    },
    '-',
    { label: t('CUTSCENE_Properties_Name_Display'), items: [name('Internal', false), name('Community', true)] },
  ]
}
