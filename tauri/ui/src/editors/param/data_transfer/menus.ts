/** `Tools > Data Transfer` and `Tools > Row Names`, and `Name Manipulation` in the menu of a row. */
import { t, type MenuItem } from '$lib/kit'
import type { CsvPanel, NamesFormat, NamesFrom, NamesPanel } from '../../../bindings/ed-param/data_transfer'
import type { RowNameScope } from '../../../bindings/ed-tools/row_names'
import type { NameEdit } from './actions'
import type { Live, MenuSettings } from './live.svelte'
import { nameUnavailable } from './names'
import { NAME, type RowKind } from './state.svelte'

/** Without a field an action is for all of them. */
export interface TransferActions {
  show: (rows: RowKind, field?: string) => void
  save: (rows: RowKind, field?: string) => void
  saveAll: (modified: boolean) => void
  import: (field?: string) => void
  importFile: (field?: string) => void
  set: (values: Partial<MenuSettings>) => void
  importNames: (from: NamesFrom | Exclude<NamesFrom['kind'], 'App'>, all: boolean) => void
  exportNames: (format: NamesFormat, all: boolean) => void
  generateNames: (scope: RowNameScope) => void
}

/** A text says why. */
type MenuDisabled = boolean | string

const item = (key: string, onselect: () => void, disabled: MenuDisabled = false, tip?: string): MenuItem => ({
  label: t(key),
  tip: tip && t(tip),
  disabled,
  onselect,
})
const menu = (key: string, items: MenuItem[], disabled: MenuDisabled = false): MenuItem => ({
  label: t(key),
  items,
  disabled,
})
/** Undefined while the panel isn't there yet, too. */
const withoutParam = (panel: { param: number | null } | undefined): MenuDisabled =>
  !panel || (panel.param === null && t('PARAM_CSV_No_Param_Selected'))

const byField = (csv: CsvPanel | undefined, run: (field: string) => void): MenuItem[] => [
  item('PARAM_DataTransfer_Export_Row_Name', () => run(NAME)),
  ...(csv?.fields ?? []).map(({ path, label }) => ({ label, onselect: () => run(path) })),
]

function exportMenu(csv: CsvPanel | undefined, act: TransferActions): MenuItem {
  const missing = withoutParam(csv)
  const rows = (kind: RowKind, key: string, count: number | undefined): MenuItem => {
    const fields = (run: TransferActions['show']) => [
      item('PARAM_DataTransfer_Export_All_Fields', () => run(kind)),
      menu(
        'PARAM_DataTransfer_Header_Export_Specific_Field',
        byField(csv, (field) => run(kind, field)),
      ),
    ]
    const items = [
      menu('PARAM_DataTransfer_Header_Export_to_Window', fields(act.show)),
      menu('PARAM_DataTransfer_Header_Export_to_File', fields(act.save)),
    ]
    return menu(key, items, missing || !count)
  }
  return menu('PARAM_DataTransfer_Header_Export_CSV', [
    rows('All', 'PARAM_DataTransfer_Export_Header_All_Rows', csv?.rows),
    '-',
    menu(
      'PARAM_DataTransfer_Export_Header_Quick_Action',
      [
        item(
          'PARAM_DataTransfer_Action_Export_Selected_Names_Wnd',
          () => act.show('Selected', NAME),
          !csv?.selected && t('PARAM_PasteMenu_No_Selection_Exists'),
        ),
        item('PARAM_DataTransfer_Action_Export_Selected_Param_Wnd', () => act.show('All')),
        item('PARAM_DataTransfer_Action_Export_Selected_Param_File', () => act.save('All')),
      ],
      missing,
    ),
    rows('Modified', 'PARAM_DataTransfer_Export_Header_Modified_Rows', csv?.modified),
    rows('Selected', 'PARAM_DataTransfer_Export_Header_Selected_Rows', csv?.selected),
    menu('PARAM_DataTransfer_Export_Header_All_Params', [
      item('PARAM_DataTransfer_Export_All_Params_to_File', () => act.saveAll(false)),
      item('PARAM_DataTransfer_Export_All_Modified_Params_to_File', () => act.saveAll(true)),
    ]),
  ])
}

function importMenu(csv: CsvPanel | undefined, act: TransferActions): MenuItem {
  const into = (run: (field?: string) => void): MenuItem[] => [
    item('PARAM_DataTransfer_Import_All_Fields', () => run()),
    item('PARAM_DataTransfer_Import_Row_Name', () => run(NAME)),
    menu(
      'PARAM_DataTransfer_Import_Specific_Field',
      (csv?.fields ?? []).map(({ path, label }) => ({ label, onselect: () => run(path) })),
    ),
  ]
  const fromFile = menu('PARAM_DataTransfer_Header_From_File', into(act.importFile))
  return menu('PARAM_DataTransfer_Header_Import_CSV', [...into(act.import), fromFile], withoutParam(csv))
}

const delimiters = [
  [',', 'PARAM_DataTransfer_Delimiter_Comma'],
  [';', 'PARAM_DataTransfer_Delimiter_Semicolon'],
  ['\t', 'PARAM_DataTransfer_Delimiter_Tab'],
] as const

function settingsMenu(settings: MenuSettings | undefined, act: TransferActions): MenuItem {
  type Switch = 'Param_CSV_Append_Only' | 'Param_CSV_Replace_Row' | 'Param_CSV_Ignore_Existing_Rows'
  const onOff = (key: Switch, text: string): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings?.[key] ?? false,
    disabled: !settings,
    onselect: () => act.set({ [key]: !settings?.[key] }),
  })
  // C# takes only the first character, and "\t" is a tab for it
  const now = settings?.Param_Export_Delimiter.replace(/^\\t.*/, '\t').charAt(0) || ','
  const delimiter = (value: string, label: string): MenuItem => ({
    label,
    checked: value === now,
    disabled: !settings,
    onselect: () => act.set({ Param_Export_Delimiter: value }),
  })
  return menu('PARAM_DataTransfer_Header_CSV_Settings', [
    onOff('Param_CSV_Ignore_Existing_Rows', 'PARAM_DataTransfer_Checkbox_Ignore_Existing_Rows'),
    onOff('Param_CSV_Append_Only', 'PARAM_DataTransfer_Checkbox_Append_Mode'),
    ...(settings?.Param_CSV_Append_Only
      ? [onOff('Param_CSV_Replace_Row', 'PARAM_DataTransfer_Checkbox_Replace_Existing')]
      : []),
    menu('PARAM_DataTransfer_Header_Delimiter', [
      ...delimiters.map(([value, key]) => delimiter(value, t(key))),
      ...(delimiters.some(([value]) => value === now) ? [] : [delimiter(now, now)]),
    ]),
  ])
}

function importNamesMenu(live: Live | undefined, act: TransferActions): MenuItem {
  const names = live?.names
  const missing = withoutParam(names)
  const from = (kind: Exclude<NamesFrom['kind'], 'App'>, key: string, text: string, all = true) =>
    menu(key, [
      item(
        'PARAM_RowNames_Action_Selected_Param',
        () => act.importNames(kind, false),
        missing,
        `${text}_Selected_Param_TT`,
      ),
      ...(all
        ? [item('PARAM_RowNames_Action_All_Params', () => act.importNames(kind, true), false, `${text}_All_Params_TT`)]
        : []),
    ])
  const onlyEmpty = live?.settings.Param_RowNameImport_ReplaceEmptyNamesOnly
  return menu('PARAM_RowNames_Menu_Header_Import', [
    ...(names?.languages ?? []).map(({ name, label }): MenuItem => {
      const app: NamesFrom = { kind: 'App', language: name }
      return {
        label: t('PARAM_RowNames_Language_Names', label),
        items: [
          item('PARAM_RowNames_Language_Selected_Param', () => act.importNames(app, false), missing),
          item('PARAM_RowNames_Language_All_Params', () => act.importNames(app, true)),
        ],
      }
    }),
    from('Json', 'PARAM_RowNames_Header_From_JSON_File', 'PARAM_RowNames_JSON'),
    from('Csv', 'PARAM_RowNames_Header_From_CSV_File', 'PARAM_RowNames_CSV', false),
    from('Text', 'PARAM_RowNames_Header_From_Legacy_Folder', 'PARAM_RowNames_Legacy'),
    '-',
    {
      label: t('PARAM_RowNames_Checkbox_Replace_Empty_Names_Only'),
      tip: t('PARAM_RowNames_Checkbox_Replace_Empty_Names_Only_TT'),
      checked: onlyEmpty ?? false,
      disabled: onlyEmpty === undefined,
      onselect: () => act.set({ Param_RowNameImport_ReplaceEmptyNamesOnly: !onlyEmpty }),
    },
  ])
}

function exportNamesMenu(names: NamesPanel | undefined, act: TransferActions): MenuItem {
  const as = (format: NamesFormat, key: string, tip: string) =>
    menu(key, [
      item('PARAM_RowNames_Action_Selected_Param', () => act.exportNames(format, false), withoutParam(names), tip),
      item('PARAM_RowNames_Action_All_Params', () => act.exportNames(format, true), false, tip),
    ])
  return menu('PARAM_RowNames_Header_Export', [
    as('Json', 'PARAM_RowNames_Header_Export_JSON', 'PARAM_RowNames_JSON_Export_TT'),
    as('Text', 'PARAM_RowNames_Header_Export_Text', 'PARAM_RowNames_Text_Export_TT'),
  ])
}

const generateMenu = (names: NamesPanel | undefined, act: TransferActions): MenuItem =>
  menu('PARAM_RowNameGen_Menu_Header', [
    item(
      'PARAM_RowNameGen_Action_Selected_Param',
      () => act.generateNames('SelectedParam'),
      withoutParam(names),
      'PARAM_RowNameGen_Menu_Selected_Param_TT',
    ),
    item(
      'PARAM_RowNameGen_Action_All_Params',
      () => act.generateNames('AllParams'),
      false,
      'PARAM_RowNameGen_Menu_All_Params_TT',
    ),
  ])

export const toolsMenu = (live: Live | undefined, act: TransferActions): MenuItem[] => [
  menu('PARAM_Tools_Header_Data_Transfer', [
    exportMenu(live?.csv, act),
    importMenu(live?.csv, act),
    settingsMenu(live?.settings, act),
  ]),
  menu('PARAM_Tools_Header_Row_Names', [
    importNamesMenu(live, act),
    exportNamesMenu(live?.names, act),
    generateMenu(live?.names, act),
  ]),
]

/** The edits are for the selected rows. */
export function nameItems(
  names: NamesPanel | undefined,
  clear: () => void,
  edit: (edit: NameEdit) => void,
  generate: () => void,
): MenuItem {
  const row = (key: string, onselect: () => void, disabled: MenuDisabled = false) =>
    item(`PARAM_RowWindow_Context_Action_${key}`, onselect, disabled, `PARAM_RowWindow_Context_Action_${key}_TT`)
  return menu('PARAM_RowWindow_Context_Name_Manipulation_Header', [
    menu('PARAM_RowNameManip_Adjust_Tab', [
      row('Clear_Text_From_Name', clear),
      row('Prepend_Text_To_Name', () => edit('Prepend')),
      row('Postpend_Text_To_Name', () => edit('Append')),
      row('Remove_Text_To_Name', () => edit('Remove')),
      item(
        'PARAM_RowNameManip_Action_Insert_Row_Name',
        () => edit('Insert'),
        false,
        'PARAM_RowNameManip_Action_Insert_Row_Name_TT',
      ),
    ]),
    menu('PARAM_RowNameManip_Inherit_Tab', [
      row('Proliferate_Name', () => edit('Give'), nameUnavailable('Give', names)),
      row('Inherit_Name_From_Ref', () => edit('Rows'), nameUnavailable('Rows', names)),
      row('Inherit_Name_From_FMG', () => edit('Texts'), nameUnavailable('Texts', names)),
      row('Inherit_Name_From_Alias', () => edit('Alias'), nameUnavailable('Alias', names)),
      row('Inherit_Name_From_Row_FMG', () => edit('RowTexts'), nameUnavailable('RowTexts', names)),
    ]),
    row('Replace', () => edit('Replace')),
    item('PARAM_RowNameGen_Context_Action', generate, false, 'PARAM_RowNameGen_Context_Action_TT'),
  ])
}
