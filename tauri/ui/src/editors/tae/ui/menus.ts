import { platform, type ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { TimeActPanels } from '../../../bindings/ed-tae/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { chooseExportFolder } from './files'
import { run } from './shared.svelte'

export const settingKeys = [
  'Interface_Alias_Wordwrap_Model_Editor',
  'TimeActEditor_Source_List_Display_Aliases',
  'TimeActEditor_Source_List_Truncate_Aliases',
  'TimeActEditor_TimeAct_List_Display_Aliases',
  'TimeActEditor_TimeAct_List_Truncate_Aliases',
  'TimeActEditor_Animation_List_Alias_Display',
  'TimeActEditor_Display_Vanilla_Markers',
  'TimeActEditor_Export_Directory',
  'TimeActEditor_Allow_Unmodified_Save',
  'TimeActEditor_Save_Krak_As_Deflate',
  'TimeActEditor_Allow_Automatic_Save',
  'TimeActEditor_Graph_Frame_Width',
  'TimeActEditor_Graph_Display_Event_Names',
  'TimeActEditor_Graph_Display_Outside_Playback',
  'TimeActEditor_Field_Name_Mode',
  'TimeActEditor_Hide_Obsolete_Fields',
  'TimeActEditor_Display_Reverse_Links',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
type TimeActSettings = Partial<Pick<Settings, Key>>
export interface Switches {
  readonly values: TimeActSettings
  set: (values: TimeActSettings) => void
}
type Switch = {
  [K in keyof TimeActSettings]-?: TimeActSettings[K] extends boolean | undefined ? K : never
}[keyof TimeActSettings]
type More = Partial<MenuItem & object>

/** The text of an entry with the one for its tooltip, which has `_TT` at the end. */
const item = (key: string, onselect: () => void, more: More = {}): MenuItem => ({
  label: t(key),
  tip: t(`${key}_TT`),
  onselect,
  ...more,
})

export const onOff = ({ values, set }: Switches, key: Switch, text: string, more: More = {}): MenuItem =>
  item(text, () => set({ [key]: !values[key] }), { checked: values[key] ?? false, ...more })

const jumpItem = (kind: 'Source' | 'Selection' | 'Animation', jump: (() => void) | undefined): MenuItem => ({
  label: t('TAE_Header_Scroll_To_Selected'),
  tip: t(`TAE_${kind}Window_Scroll_To_Selected_TT`),
  disabled: !jump,
  onselect: jump,
})

const aliasItems = (list: 'Source' | 'TimeAct', settings: Switches): MenuItem[] => {
  const aliases = `TimeActEditor_${list}_List_Display_Aliases` as const
  const truncate = `TimeActEditor_${list}_List_Truncate_Aliases` as const
  return [
    onOff(settings, aliases, 'EDITOR_Alias_Display'),
    onOff(settings, truncate, 'EDITOR_Alias_Truncate', {
      disabled: !settings.values[aliases],
    }),
    onOff(settings, 'Interface_Alias_Wordwrap_Model_Editor', 'TAE_SourceWindow_Wrap_Aliases', {
      disabled: !settings.values[aliases] || !!settings.values[truncate],
    }),
  ]
}

const exportFolder = ({ values }: Switches): MenuItem[] => {
  const folder = values.TimeActEditor_Export_Directory ?? ''
  return [
    {
      label: t('TAE_SelectionWindow_Context_Set_Export_Folder'),
      tip: t('TAE_SelectionWindow_Context_Set_Export_Folder_TT', folderText(values)),
      onselect: () => run(chooseExportFolder()),
    },
    {
      label: t('TAE_SelectionWindow_Context_Open_Export_Folder'),
      disabled: !folder,
      onselect: () => run(platform.openFolder(folder)),
    },
  ]
}
const folderText = (values: TimeActSettings) =>
  values.TimeActEditor_Export_Directory || t('TAE_SelectionWindow_Export_Folder_Unset')

export const sourceCog = (settings: Switches, jump: (() => void) | undefined): MenuItem[] => [
  jumpItem('Source', jump),
  '-',
  ...aliasItems('Source', settings),
]

export const timeActCog = (settings: Switches, jump: (() => void) | undefined): MenuItem[] => [
  jumpItem('Selection', jump),
  '-',
  onOff(settings, 'TimeActEditor_Display_Vanilla_Markers', 'TAE_Editor_Options_Vanilla_Markers'),
  ...aliasItems('TimeAct', settings),
  '-',
  { label: t('TAE_Header_Export_Folder_Menu'), items: exportFolder(settings) },
]

export interface TimeActActions {
  duplicate: () => void
  remove: () => void
  rename: () => void
  revert: () => void
  restore: () => void
  register: () => void
  importFile: () => void
  exportFile: () => void
}

/** The one time act of a behavior file is found by its name and ID, so it can't get others. */
export function timeActMenu(
  row: ListRow | undefined,
  { kind, whyNotRegister }: TimeActPanels,
  settings: Switches,
  act: TimeActActions,
): MenuItem[] {
  if (!row) return []
  const texts = 'TAE_SelectionWindow_Context'
  const isAction = kind === 'Behavior'
  const why = isAction ? t('TAE_SelectionWindow_Action_Source_Disabled_TT') : false
  const removed = Number(row.cells[4])
  return [
    item(`${texts}_Duplicate`, act.duplicate, { disabled: why }),
    item(`${texts}_Delete`, act.remove, { disabled: why, danger: true }),
    { label: `${t(`${texts}_Rename`)}...`, disabled: why, onselect: act.rename },
    '-',
    item('TAE_Vanilla_Revert_TimeAct', act.revert, { disabled: row.vanilla !== 'Modified' }),
    {
      label: t('TAE_Vanilla_Restore_Animations', removed),
      tip: t('TAE_Vanilla_Restore_Animations_TT'),
      disabled: !removed,
      onselect: act.restore,
    },
    '-',
    item(`${texts}_Register`, act.register, { disabled: why || (whyNotRegister ?? false) }),
    '-',
    item(`${texts}_Import`, act.importFile, { disabled: why }),
    {
      label: t(`${texts}_Export`),
      tip: t(`${texts}_Export_TT`, folderText(settings.values)),
      onselect: act.exportFile,
    },
    ...exportFolder(settings),
  ]
}

const aliasModes = ['Wrap', 'Truncate', 'Hide'] as const
export const aliasModeOf = ({ values }: Switches) =>
  aliasModes[values.TimeActEditor_Animation_List_Alias_Display ?? 0] ?? 'Wrap'
const aliasModeText = (mode: (typeof aliasModes)[number]) => t(`TAE_AnimationWindow_Alias_Display_${mode}`)

const nameModes = ['Annotation', 'Internal'] as const

export const propertiesCog = (settings: Switches): MenuItem[] => [
  {
    label: t('TAE_PropertiesWindow_Field_Names_Menu'),
    items: nameModes.map((mode, at) => ({
      label: t(`TAE_PropertiesWindow_Field_Name_Mode_${mode}`),
      checked: (settings.values.TimeActEditor_Field_Name_Mode ?? 0) === at,
      onselect: () => settings.set({ TimeActEditor_Field_Name_Mode: at }),
    })),
  },
  '-',
  onOff(settings, 'TimeActEditor_Hide_Obsolete_Fields', 'TAE_PropertiesWindow_Hide_Obsolete_Fields'),
  onOff(settings, 'TimeActEditor_Display_Reverse_Links', 'TAE_PropertiesWindow_Show_Reverse_Links'),
]

/** The button that steps through the ways of showing aliases. */
export function aliasStep(settings: Switches) {
  const mode = aliasModeOf(settings)
  const next = (aliasModes.indexOf(mode) + 1) % aliasModes.length
  return {
    icon: ({ Wrap: 'Paragraph', Truncate: 'TextWidth', Hide: 'EyeSlash' } as const)[mode],
    tip: t('TAE_AnimationWindow_Alias_Display_TT', aliasModeText(mode), aliasModeText(aliasModes[next]!)),
    onclick: () => settings.set({ TimeActEditor_Animation_List_Alias_Display: next }),
  }
}

export interface AnimationActions {
  copy: () => void
  duplicate: () => void
  changeId: () => void
  remove: () => void
  revert: () => void
  importFile: () => void
  exportFile: () => void
  combo: () => void
  editClip: () => void
  register: () => void
  create: () => void
  paste: () => void
  sort: () => void
  exportAll: () => void
}

/** What is about the whole list. */
function animationList({ copied }: TimeActPanels, settings: Switches, act: AnimationActions): MenuItem[] {
  const texts = 'TAE_AnimationWindow_Context'
  return [
    item(`${texts}_Create`, act.create),
    {
      label: copied === null ? t(`${texts}_Paste`) : t(`${texts}_Paste_Named`, copied),
      tip: t(`${texts}_Paste_TT`),
      shortcut: keyText('Paste'),
      disabled: copied === null,
      onselect: act.paste,
    },
    item(`${texts}_Sort`, act.sort),
    '-',
    {
      label: t(`${texts}_Export_All_HKX`),
      tip: t(`${texts}_Export_All_HKX_TT`, folderText(settings.values)),
      onselect: act.exportAll,
    },
    ...exportFolder(settings),
  ]
}

/** `canEditClip`: the project has the Animation Editor. */
export function animationMenu(
  row: ListRow | undefined,
  panel: TimeActPanels,
  settings: Switches,
  canEditClip: boolean,
  act: AnimationActions,
): MenuItem[] {
  if (!panel.isReadable) return []
  if (!row) return animationList(panel, settings, act)
  const texts = 'TAE_AnimationWindow_Context'
  const hasClip = canEditClip && panel.kind !== 'Behavior'
  return [
    item(`${texts}_Copy`, act.copy, { shortcut: keyText('Copy') }),
    item(`${texts}_Duplicate`, act.duplicate, { shortcut: keyText('Duplicate') }),
    item(`${texts}_Change_ID`, act.changeId, { shortcut: 'F2' }),
    item(`${texts}_Delete`, act.remove, { shortcut: keyText('Delete'), danger: true }),
    item('TAE_Vanilla_Revert_Animation', act.revert, { disabled: row.vanilla !== 'Modified' }),
    '-',
    item(`${texts}_Import_HKX`, act.importFile),
    {
      label: t(`${texts}_Export_HKX`),
      tip: t(`${texts}_Export_HKX_TT`, folderText(settings.values)),
      onselect: act.exportFile,
    },
    '-',
    item(`${texts}_Add_To_Combo`, act.combo),
    item(`${texts}_Edit_Clip`, act.editClip, { disabled: hasClip ? false : t(`${texts}_Edit_Clip_Unavailable`) }),
    item(`${texts}_Register`, act.register, { disabled: panel.whyNotRegister ?? false }),
    '-',
    ...animationList(panel, settings, act),
  ]
}

export const animationCog = (
  panel: TimeActPanels,
  settings: Switches,
  jump: (() => void) | undefined,
  act: AnimationActions,
): MenuItem[] => [
  jumpItem('Animation', jump),
  '-',
  {
    label: t('TAE_AnimationWindow_Alias_Display_Menu'),
    items: aliasModes.map((mode, at) => ({
      label: aliasModeText(mode),
      checked: aliasModeOf(settings) === mode,
      onselect: () => settings.set({ TimeActEditor_Animation_List_Alias_Display: at }),
    })),
  },
  ...(panel.isReadable ? ['-' as const, ...animationList(panel, settings, act)] : []),
]

export const saveSettings = (settings: Switches, isEldenRing: boolean): MenuItem[] => [
  onOff(settings, 'TimeActEditor_Allow_Unmodified_Save', 'EDITOR_Menubar_Allow_Unmodified_Save'),
  ...(isEldenRing ? [onOff(settings, 'TimeActEditor_Save_Krak_As_Deflate', 'TAE_Editor_Save_Krak_As_Deflate')] : []),
  onOff(settings, 'TimeActEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
]
