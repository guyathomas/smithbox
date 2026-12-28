import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { DuplicateTarget } from '../../../bindings/ed-param/edit_core'
import type { ParamsPanel, RowPinChange, RowsPanel, RowText } from '../../../bindings/ed-param/ui_shell_lists'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { nameMenu } from '../data_transfer/rowMenu'
import { searchForReferences } from '../finders_compare/find'

export const paramSettings = [
  'ParamEditor_Enable_Compact_Mode',
  'ParamEditor_Param_List_Display_Community_Names',
  'ParamEditor_Param_List_Display_Categories',
  'ParamEditor_Param_List_Display_StayParams',
  'ParamEditor_Param_List_Display_FarModelParams',
  'ParamEditor_Param_List_Pinned_Stay_Visible',
  'Param_PinGroups_ShowOnlyPinnedParams',
] as const satisfies readonly (keyof Settings)[]
export type ParamSettings = Partial<Pick<Settings, (typeof paramSettings)[number]>>

export const rowSettings = [
  'ParamEditor_Enable_Compact_Mode',
  'ParamEditor_Enable_Table_Borders',
  'ParamEditor_Row_List_Enable_Line_Wrapping',
  'ParamEditor_Row_List_Display_Modified_Row_Bg',
  'ParamEditor_Row_List_Pinned_Stay_Visible',
  'Param_PinGroups_ShowOnlyPinnedRows',
  'ParamEditor_Row_List_Display_Decorators',
  'ParamEditor_Row_Context_Display_Row_Name_Input',
  'ParamEditor_Allow_Unmodified_Save',
  'ParamEditor_Allow_Automatic_Save',
] as const satisfies readonly (keyof Settings)[]
export type RowSettings = Partial<Pick<Settings, (typeof rowSettings)[number]>>

export interface Filter {
  is: (text: string) => boolean
  /** Searches for it, or for nothing when it is searched already. */
  toggle: (text: string) => void
}

const filterItem = (text: string, search: string, filter: Filter): MenuItem => ({
  label: t(text),
  tip: t(`${text}_TT`),
  checked: filter.is(search),
  onselect: () => filter.toggle(search),
})

export function paramCog(
  settings: ParamSettings,
  panel: ParamsPanel,
  set: (values: ParamSettings) => void,
  filter: Filter,
): MenuItem[] {
  const onOff = (key: keyof ParamSettings, text: string): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings[key] ?? false,
    onselect: () => set({ [key]: !settings[key] }),
  })
  const names = (community: boolean, text: string): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings.ParamEditor_Param_List_Display_Community_Names === community,
    onselect: () => set({ ParamEditor_Param_List_Display_Community_Names: community }),
  })
  return [
    filterItem('PARAM_ParamWindow_CogMenu_Filter_Modified_Action', 'modified', filter),
    '-',
    {
      label: t('PARAM_ParamWindow_ParamList_Name_Display'),
      items: [
        names(false, 'PARAM_ParamWindow_NameDisplay_Internal'),
        names(true, 'PARAM_ParamWindow_NameDisplay_Community'),
      ],
    },
    {
      label: t('PARAM_ParamWindow_ParamList'),
      items: [
        onOff('ParamEditor_Param_List_Display_Categories', 'PARAM_ParamWindow_DisplayParamCategories'),
        ...(panel.stayParams.length
          ? [onOff('ParamEditor_Param_List_Display_StayParams', 'PARAM_ParamWindow_DisplayStayParams')]
          : []),
        ...(panel.hasFarModels
          ? [onOff('ParamEditor_Param_List_Display_FarModelParams', 'PARAM_ParamWindow_DisplayFarParams')]
          : []),
      ],
    },
  ]
}

export interface ParamActions {
  copy: (text: string) => void
  pin: (param: string, pinned: boolean) => void
  export: (param: number) => void
  reset: (param: number, name: string) => void
}

export function paramMenu(row: ListRow, pins: string[], stays: boolean, act: ParamActions): MenuItem[] {
  const [, name = '', type = ''] = row.cells
  const isPinned = pins.includes(name)
  const pin = isPinned ? 'PARAM_ParamWindow_Context_Action_Unpin' : 'PARAM_ParamWindow_Context_Action_Pin'
  const items: MenuItem[] = [
    { heading: t('PARAM_ParamWindow_Context_ParamType', type) },
    { label: t('PARAM_ParamWindow_Context_Action_Copy_Name'), onselect: () => act.copy(name) },
    { label: t('PARAM_ParamWindow_Context_Action_Copy_Type'), onselect: () => act.copy(type) },
  ]
  // A stay param has neither rows nor a pin
  if (stays) return items
  return [
    ...items,
    '-',
    { label: t(pin), tip: t(`${pin}_TT`), onselect: () => act.pin(name, !isPinned) },
    {
      label: t('PARAM_ParamWindow_Context_Action_Export_Loose_Param'),
      tip: t('PARAM_ParamWindow_Context_Action_Export_Loose_Param_TT'),
      onselect: () => act.export(row.id),
    },
    {
      label: t('PARAM_ParamWindow_Context_Action_Reset_To_Vanilla'),
      tip: t('PARAM_ParamWindow_Context_Action_Reset_To_Vanilla_TT'),
      danger: true,
      onselect: () => act.reset(row.id, name),
    },
  ]
}

export function rowCog(settings: RowSettings, set: (values: RowSettings) => void, filter: Filter): MenuItem[] {
  const onOff = (
    key: 'ParamEditor_Row_List_Display_Modified_Row_Bg' | 'ParamEditor_Row_List_Display_Decorators',
    text: string,
  ): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings[key] ?? false,
    onselect: () => set({ [key]: !settings[key] }),
  })
  return [
    filterItem('PARAM_RowWindow_CogMenu_Filter_Modified_Action', 'modified', filter),
    filterItem('PARAM_RowWindow_CogMenu_Filter_Added_Action', 'added', filter),
    '-',
    {
      label: t('PARAM_RowWindow_CogMenu_Row_List'),
      items: [
        onOff('ParamEditor_Row_List_Display_Modified_Row_Bg', 'PARAM_RowWindow_CogMenu_Display_Modified_Background'),
        onOff('ParamEditor_Row_List_Display_Decorators', 'PARAM_RowWindow_CogMenu_Display_Text_References'),
      ],
    },
  ]
}

/** Each is for the selected rows. */
export interface RowActions {
  add: () => void
  edit: (row: ListRow) => void
  copy: () => void
  paste: () => void
  remove: () => void
  duplicate: () => void
  duplicateWith: () => void
  duplicateTo: (target: number) => void
  revert: () => void
  pin: (change: RowPinChange) => void
  compare: (row: number | null) => void
  copyText: (text: RowText) => void
  jump: () => void
  /** Lists what refers to the row. */
  usedBy: (row: ListRow) => void
  goToText: (row: number) => void
  massEdit: (how: 'Palette' | 'Autofill') => void
}

/** The game's text for a row. Undefined when it has none. */
export const gameText = (row: ListRow, panel: RowsPanel) => row.cells[panel.hasChances ? 5 : 3]

/** `row` is what the menu was opened at, and is selected by then, although `panel` may not say so yet. */
export function rowMenu(
  row: ListRow | undefined,
  panel: RowsPanel,
  settings: RowSettings,
  targets: DuplicateTarget[],
  act: RowActions,
  jumps: MenuItem[] = [],
): MenuItem[] {
  const paste: MenuItem = {
    label: t('PARAM_RowWindow_Context_Action_Paste'),
    shortcut: keyText('Paste'),
    onselect: act.paste,
  }
  const add: MenuItem = {
    label: t('PARAM_RowWindow_Add_Row'),
    tip: t('PARAM_RowWindow_Add_Row_TT'),
    onselect: act.add,
  }
  if (!row) return [paste, add]
  const count = row.selected ? panel.selected : 1
  const resettable = row.selected ? panel.resettable : row.vanilla === 'Added' || row.vanilla === 'None' ? 0 : 1
  const copyText = (text: RowText, key: string): MenuItem => ({
    label: t(key),
    tip: t(`${key}_TT`),
    onselect: () => act.copyText(text),
  })
  const pin = (change: RowPinChange, key: string, disabled = false): MenuItem => ({
    label: t(key),
    tip: t(`${key}_TT`),
    disabled,
    onselect: () => act.pin(change),
  })
  return [
    { heading: t('PARAM_RowWindow_Context_Row_Selection_Count_TT', count) },
    ...(settings.ParamEditor_Row_Context_Display_Row_Name_Input === false
      ? []
      : [
          {
            label: t('PARAM_RowWindow_Edit_Row'),
            tip: t('PARAM_RowWindow_Edit_Row_TT'),
            onselect: () => act.edit(row),
          },
        ]),
    { label: t('PARAM_RowWindow_Context_Action_Copy'), shortcut: keyText('Copy'), onselect: act.copy },
    paste,
    { label: t('PARAM_RowWindow_Context_Action_Delete'), shortcut: keyText('Delete'), onselect: act.remove },
    add,
    '-',
    { label: t('PARAM_RowWindow_Context_Duplicate_Header'), shortcut: keyText('Duplicate'), onselect: act.duplicate },
    { label: t('PARAM_RowWindow_Duplicate_Options'), onselect: act.duplicateWith },
    ...(targets.length
      ? [
          {
            label: t('PARAM_RowWindow_Context_DuplicateTo_Header'),
            tip: t('PARAM_RowWindow_Context_DuplicateTo_Header_TT'),
            items: targets.map((target) => ({ label: target.name, onselect: () => act.duplicateTo(target.param) })),
          },
        ]
      : []),
    '-',
    {
      label: t('PARAM_RowWindow_Context_Action_Revert_to_Default'),
      tip: t('PARAM_RowWindow_Context_Action_Revert_to_Default_TT'),
      disabled: !resettable,
      onselect: act.revert,
    },
    {
      label: t('PARAM_RowWindow_Context_Pinning_Header'),
      items: [
        pin('Pin', 'PARAM_RowWindow_Context_Action_Pin'),
        pin('Unpin', 'PARAM_RowWindow_Context_Action_Unpin', !panel.pins.length),
        pin('Clear', 'PARAM_RowWindow_Context_Action_Unpin_All', !panel.pins.length),
        pin('ClearAll', 'PARAM_RowWindow_Context_Action_Unpin_All_Params', !panel.hasPins),
      ],
    },
    {
      label: t('PARAM_RowWindow_Context_Search_Header'),
      items: [
        {
          label: t('PARAM_QuickSearch_Search_For_References'),
          tip: t('PARAM_QuickSearch_Search_For_References_TT'),
          onselect: () => searchForReferences(row.cells[0] ?? ''),
        },
        { label: t('PARAM_ReverseLookup_Search_for_References'), onselect: () => act.usedBy(row) },
      ],
    },
    {
      label: t('PARAM_RowWindow_Context_Comparison_Header'),
      items: [
        {
          label: t('PARAM_RowWindow_Context_Action_Set_Compare_Row'),
          tip: t('PARAM_RowWindow_Context_Action_Set_Compare_Row_TT'),
          onselect: () => act.compare(row.id),
        },
        {
          label: t('PARAM_RowWindow_Context_Action_Clear_Compare_Row'),
          tip: t('PARAM_RowWindow_Context_Action_Clear_Compare_Row_TT'),
          disabled: !panel.compareRow,
          onselect: () => act.compare(null),
        },
      ],
    },
    nameMenu(),
    {
      label: t('PARAM_RowWindow_Context_Info_Header'),
      items: [
        copyText('Ids', 'PARAM_RowWindow_Context_Action_Copy_ID'),
        copyText('Names', 'PARAM_RowWindow_Context_Action_Copy_Name'),
        copyText('IdsAndNames', 'PARAM_RowWindow_Context_Action_Copy_ID_And_Name'),
      ],
    },
    ...(jumps.length ? [{ label: t('PARAM_RowWindow_Context_Jump_Header'), items: jumps }] : []),
    // The game's text of the row
    ...(gameText(row, panel) === undefined
      ? []
      : [
          {
            label: t('PARAM_RowDecorator_Action_Go_To_Text'),
            tip: t('PARAM_RowDecorator_Action_Go_To_Text_TT'),
            onselect: () => act.goToText(row.id),
          },
        ]),
    {
      label: t('PARAM_RowWindow_Context_MassEdit_Header'),
      items: [
        {
          label: t('PARAM_RowWindow_Context_Action_Command_Palette'),
          tip: t('PARAM_RowWindow_Context_Action_Command_Palette_TT'),
          onselect: () => act.massEdit('Palette'),
        },
        {
          label: t('PARAM_RowWindow_Context_Autofill_Header'),
          tip: t('PARAM_RowWindow_Context_Autofill_Header_TT'),
          onselect: () => act.massEdit('Autofill'),
        },
      ],
    },
  ]
}

/** `Edit > Param Row` */
export function rowMenubar(panel: RowsPanel | undefined, targets: DuplicateTarget[], act: RowActions): MenuItem {
  const disabled = !panel?.selected
  const item = (key: string, shortcut: string | undefined, onselect: () => void, off = disabled): MenuItem => ({
    label: t(key),
    tip: t(`${key}_TT`),
    shortcut,
    disabled: off,
    onselect,
  })
  return {
    label: t('PARAM_Menubar_Header_Param_Row'),
    items: [
      item('PARAM_RowWindow_Add_Row', undefined, act.add, panel?.param == null),
      item('PARAM_Menubar_Action_Duplicate', keyText('Duplicate'), act.duplicate),
      {
        label: t('PARAM_Menubar_Action_Duplicate_to_Commutative_Param'),
        tip: t('PARAM_Menubar_Action_Duplicate_to_Commutative_Param_TT'),
        disabled: disabled || !targets.length,
        items: targets.map((target) => ({ label: target.name, onselect: () => act.duplicateTo(target.param) })),
      },
      item('PARAM_Menubar_Action_Delete', keyText('Delete'), act.remove),
      item('PARAM_Menubar_Action_Copy', keyText('Copy'), act.copy),
      item('PARAM_Menubar_Action_Paste', keyText('Paste'), act.paste, panel?.param == null),
      item('PARAM_Menubar_Action_Jump', keyText('Jump'), act.jump),
    ],
  }
}
