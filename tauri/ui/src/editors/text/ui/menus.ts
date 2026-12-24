import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type {
  TextContainerRow,
  TextFileRow,
  TextLanguageName,
  TextPanel,
  TextSearch,
} from '../../../bindings/ed-text/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { copyText } from './shared.svelte'

export const settingKeys = [
  'TextEditor_Container_List_Display_Community_Names',
  'TextEditor_Container_List_Display_Primary_Category_Only',
  'TextEditor_Container_List_Display_Source_Path',
  'TextEditor_Container_List_Hide_Unused_Containers',
  'TextEditor_Text_File_List_Display_Community_Names',
  'TextEditor_Text_File_List_Display_ID',
  'TextEditor_Text_File_List_Grouped_Display',
  'TextEditor_Text_Entry_List_Display_Null_Entries',
  'TextEditor_Text_Entry_List_Display_Null_Text',
  'TextEditor_Text_Entry_List_Truncate_Name',
  'TextEditor_Text_Entry_Enable_Grouped_Entries',
  'TextEditor_Contents_Reference_Category',
  'TextEditor_Contents_Reference_Use_Vanilla',
  'TextEditor_Contents_Show_Reference',
  'TextEditor_Contents_Show_Text_Preview',
  'TextEditor_Contents_Wrap_Text',
  'TextEditor_Allow_Unmodified_Save',
  'TextEditor_Allow_Automatic_Save',
] as const satisfies readonly (keyof Settings)[]
export type TextSettings = Partial<Pick<Settings, (typeof settingKeys)[number]>>
type SetSettings = (values: TextSettings) => void

type Switch = {
  [K in keyof TextSettings]-?: TextSettings[K] extends boolean | undefined ? K : never
}[keyof TextSettings]

/** The text of an entry with the one for its tooltip, which has `_TT` at the end. */
const item = (key: string, onselect: () => void, more: Partial<MenuItem & object> = {}): MenuItem => ({
  label: t(key),
  tip: t(`${key}_TT`),
  onselect,
  ...more,
})

const onOff = (
  settings: TextSettings,
  set: SetSettings,
  key: Switch,
  text = `PREF_${key}`,
  tip = `${text}_TT`,
): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: settings[key] ?? false,
  onselect: () => set({ [key]: !settings[key] }),
})

/** The searches that are a word of their own. */
type Term = 'modified' | 'added' | 'deleted'
export const isSearched = (search: TextSearch, term: Term) => search.text.trim().toLowerCase() === term
/** Between the word and nothing. */
export const toggled = (search: TextSearch, term: Term) => (isSearched(search, term) ? '' : term)

type OnSearch = (text: string, exact: boolean) => unknown
const filter = (key: string, term: Term, search: TextSearch, onsearch: OnSearch): MenuItem =>
  item(key, () => void onsearch(toggled(search, term), search.exact), { checked: isSearched(search, term) })

const names = (settings: TextSettings, set: SetSettings, key: Switch): MenuItem => ({
  label: t('TEXT_CogMenu_Name_Display'),
  items: (['Internal', 'Community'] as const).map((kind) =>
    item(`TEXT_CogMenu_Name_Display_${kind}`, () => set({ [key]: kind === 'Community' }), {
      checked: (settings[key] ?? false) === (kind === 'Community'),
    }),
  ),
})

export const containerCog = (
  settings: TextSettings,
  set: SetSettings,
  search: TextSearch,
  onsearch: OnSearch,
): MenuItem[] => [
  filter('TEXT_CogMenu_Filter_Modified', 'modified', search, onsearch),
  '-',
  names(settings, set, 'TextEditor_Container_List_Display_Community_Names'),
  {
    label: t('TEXT_CogMenu_Container_List'),
    items: [
      onOff(settings, set, 'TextEditor_Container_List_Display_Primary_Category_Only'),
      onOff(settings, set, 'TextEditor_Container_List_Hide_Unused_Containers'),
      onOff(settings, set, 'TextEditor_Container_List_Display_Source_Path'),
    ],
  },
]

export const fileCog = (
  settings: TextSettings,
  set: SetSettings,
  search: TextSearch,
  onsearch: OnSearch,
): MenuItem[] => [
  filter('TEXT_CogMenu_Filter_Modified', 'modified', search, onsearch),
  '-',
  names(settings, set, 'TextEditor_Text_File_List_Display_Community_Names'),
  {
    label: t('TEXT_CogMenu_File_List'),
    items: [
      onOff(settings, set, 'TextEditor_Text_File_List_Grouped_Display'),
      onOff(settings, set, 'TextEditor_Text_File_List_Display_ID'),
    ],
  },
]

export function containerMenu({ info }: TextContainerRow, panel: TextPanel | undefined): MenuItem[] {
  // Only what a view shows is known that well
  const shown = panel?.container?.container === info.container && info.read ? panel : undefined
  return [
    { heading: t('TEXT_ContainerList_Context_Header_Information') },
    { label: t('TEXT_ContainerList_Context_Filename', info.name), onselect: () => copyText(info.name) },
    { label: t('TEXT_ContainerList_Context_Path', info.path), onselect: () => copyText(info.path) },
    '-',
    ...(shown
      ? [
          {
            heading: t(
              'TEXT_ContainerList_Context_Type',
              t(shown.isLoose ? 'TEXT_ENUM_TextContainerType_Loose' : 'TEXT_ENUM_TextContainerType_BND'),
            ),
          },
          { heading: t('TEXT_ContainerList_Context_Compression_Type', shown.compression) },
        ]
      : []),
    { heading: t('TEXT_ContainerList_Context_Display_Category', info.languageName) },
  ]
}

export const fileMenu = ({ info }: TextFileRow): MenuItem[] => [
  { heading: t('TEXT_FileList_Context_Header_Information') },
  { label: t('TEXT_ContainerList_Context_ID', info.id), onselect: () => copyText(String(info.id)) },
  { label: t('TEXT_ContainerList_Context_Name', info.name), onselect: () => copyText(info.name) },
]

export interface EntryActions {
  create: () => void
  duplicate: () => void
  duplicateBy: () => void
  remove: () => void
  copyText: () => void
  copy: () => void
  paste: () => void
  pasteAsNew: () => void
  edit: () => void
  revert: () => void
  restore: (all: boolean) => void
  showSelection: () => void
  selectAll: () => void
}

export interface CanDo {
  /** Something is selected. */
  selected: boolean
  /** A file is shown. */
  file: boolean
  /** Something was copied. */
  paste: boolean
  /** The texts are compared with the game's. */
  compare: boolean
}

const editItems = (can: CanDo, act: EntryActions): MenuItem[] => [
  {
    label: t('TEXT_Menubar_Action_Create'),
    tip: t('TEXT_Menubar_Action_Create_TT'),
    shortcut: keyText('TextEditor_Create_New_Entry'),
    onselect: act.create,
  },
  item('TEXT_Menubar_Action_Duplicate', act.duplicate, { shortcut: keyText('Duplicate'), disabled: !can.selected }),
  {
    label: t('TEXT_Duplicate_By_Action'),
    tip: t('TEXT_Duplicate_By_Action_TT'),
    shortcut: keyText('TextEditor_Configurable_Duplicate'),
    disabled: !can.selected,
    onselect: act.duplicateBy,
  },
  item('TEXT_Menubar_Action_Delete', act.remove, {
    shortcut: keyText('Delete'),
    danger: true,
    disabled: !can.selected,
  }),
]

const clipboardItems = (can: CanDo, act: EntryActions): MenuItem[] => [
  item('TEXT_EntryClipboard_Copy', act.copy, { shortcut: keyText('Copy'), disabled: !can.selected }),
  item('TEXT_EntryClipboard_Paste', act.paste, { shortcut: keyText('Paste'), disabled: !can.paste || !can.file }),
  item('TEXT_EntryClipboard_Paste_As_New', act.pasteAsNew, {
    shortcut: keyText('TextEditor_Paste_As_New_Entries'),
    disabled: !can.paste || !can.file,
  }),
]

const changeItems = (can: CanDo, act: EntryActions): MenuItem[] => [
  item('TEXT_BulkEdit_Action', act.edit, { disabled: !can.selected }),
  item('TEXT_Vanilla_Revert', act.revert, {
    disabled: !can.selected || (!can.compare && t('TEXT_Vanilla_Cache_Disabled')),
  }),
]

/** In the Edit menu. */
export const entryMenubar = (can: CanDo, act: EntryActions): MenuItem[] => [
  ...editItems(can, act),
  '-',
  ...clipboardItems(can, act),
  '-',
  ...changeItems(can, act),
]

export function entryMenu(
  row: ListRow | undefined,
  deleted: TextPanel['deleted'],
  can: CanDo,
  act: EntryActions,
): MenuItem[] {
  if (deleted) {
    const all = {
      label: t('TEXT_Vanilla_Restore_All', deleted.count),
      disabled: !deleted.count,
      onselect: () => act.restore(true),
    }
    return row ? [{ label: t('TEXT_Vanilla_Restore'), onselect: () => act.restore(false) }, all] : [all]
  }
  if (!row) return clipboardItems({ ...can, selected: false }, act).slice(1)
  // The menu can open before the panel follows the click
  const now = { ...can, selected: true }
  return [
    ...editItems(now, act),
    '-',
    item('TEXT_ContainerList_Context_Action_Copy_Text', act.copyText),
    ...clipboardItems(now, act),
    '-',
    ...changeItems(now, act),
  ]
}

export const entryCog = (
  settings: TextSettings,
  set: SetSettings,
  search: TextSearch,
  onsearch: OnSearch,
  act: EntryActions,
): MenuItem[] => [
  filter('TEXT_CogMenu_Filter_Modified', 'modified', search, onsearch),
  filter('TEXT_CogMenu_Filter_Added', 'added', search, onsearch),
  filter('TEXT_CogMenu_Show_Deleted', 'deleted', search, onsearch),
  {
    label: t('TEXT_CogMenu_Focus_Selection'),
    tip: t('TEXT_EntryList_Focus_Selection_TT', keyText('Jump') ?? '', keyText('Find') ?? ''),
    onselect: act.showSelection,
  },
  { label: t('TEXT_CogMenu_Select_All'), tip: t('TEXT_EntryList_Select_All_TT'), onselect: act.selectAll },
  '-',
  {
    label: t('TEXT_CogMenu_Entry_List'),
    items: [
      onOff(settings, set, 'TextEditor_Text_Entry_List_Display_Null_Entries', 'TEXT_CogMenu_Display_Null_Entries'),
      onOff(settings, set, 'TextEditor_Text_Entry_List_Display_Null_Text'),
      onOff(settings, set, 'TextEditor_Text_Entry_List_Truncate_Name'),
    ],
  },
]

export const contentsCog = (settings: TextSettings, set: SetSettings, languages: TextLanguageName[]): MenuItem[] => {
  const vanilla = settings.TextEditor_Contents_Reference_Use_Vanilla ?? false
  return [
    onOff(settings, set, 'TextEditor_Contents_Show_Text_Preview', 'TEXT_CogMenu_Show_Text_Preview'),
    onOff(settings, set, 'TextEditor_Contents_Wrap_Text', 'TEXT_CogMenu_Wrap_Text'),
    onOff(
      settings,
      set,
      'TextEditor_Contents_Show_Reference',
      'TEXT_CogMenu_Show_Reference',
      'TEXT_Reference_Toggle_TT',
    ),
    '-',
    {
      label: t('TEXT_CogMenu_Reference_Source'),
      tip: t('TEXT_Reference_Source_TT'),
      items: [
        item('TEXT_Reference_Source_Vanilla', () => set({ TextEditor_Contents_Reference_Use_Vanilla: true }), {
          checked: vanilla,
        }),
        ...languages.map(({ category, name }): MenuItem => ({
          label: name,
          checked: !vanilla && settings.TextEditor_Contents_Reference_Category === category,
          onselect: () =>
            set({
              TextEditor_Contents_Reference_Use_Vanilla: false,
              TextEditor_Contents_Reference_Category: category,
            }),
        })),
      ],
    },
  ]
}

export const saveSettings = (settings: TextSettings, set: SetSettings): MenuItem[] =>
  (['Allow_Unmodified_Save', 'Allow_Automatic_Save'] as const).map((key) =>
    onOff(settings, set, `TextEditor_${key}`, `EDITOR_Menubar_${key}`),
  )
