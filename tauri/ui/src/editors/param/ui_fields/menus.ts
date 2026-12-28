import type { PropertyRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import type { FieldsPanel, PinChange } from '../../../bindings/ed-param/ui_fields'
import type { Settings } from '../../../bindings/sb-settings/settings'

/** The settings that change what the panel shows. */
export const settingKeys = [
  'ParamEditor_Enable_Compact_Mode',
  'ParamEditor_FieldNameMode',
  'ParamEditor_Field_List_Tooltip_Mode',
  'ParamEditor_Field_List_Display_Offsets',
  'ParamEditor_Field_List_Display_Padding',
  'ParamEditor_Field_List_Display_Modified_Field_Bg',
  'ParamEditor_Field_List_Enable_Field_Layouts',
  'ParamEditor_Field_List_Pinned_Stay_Visible',
  'Param_PinGroups_ShowOnlyPinnedFields',
  'ParamEditor_Field_Context_Display_Field_Value_Distribution',
  'Param_ShowVanillaColumn',
  'Param_ShowAuxColumn',
] as const satisfies readonly (keyof Settings)[]

export type PanelSettings = Partial<Pick<Settings, (typeof settingKeys)[number]>>
type Switch = Exclude<(typeof settingKeys)[number], 'ParamEditor_FieldNameMode' | 'ParamEditor_Field_List_Tooltip_Mode'>

/** `ParamFieldNameMode` */
const nameModes = [
  [0, 'PARAM_FieldWindow_CogMenu_Name_Display_Internal'],
  [1, 'PARAM_FieldWindow_CogMenu_Name_Display_Community'],
  [2, 'PARAM_FieldWindow_CogMenu_Name_Display_Internal_Community'],
  [3, 'PARAM_FieldWindow_CogMenu_Name_Display_Community_Internal'],
] as const

/** The menu of the cog. Stay params have no groups, no offsets and nothing to compare with but the game. */
export function cogMenu(
  settings: PanelSettings,
  isStay: boolean,
  set: (values: PanelSettings) => void,
  filter: { modified: boolean; toggle: () => void },
): MenuItem[] {
  const onOff = (key: Switch, text: string): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: settings[key] ?? false,
    onselect: () => set({ [key]: !settings[key] }),
  })
  const row = (item: MenuItem) => (isStay ? [] : [item])
  return [
    ...row({
      label: t('PARAM_FieldWindow_CogMenu_Filter_By_Modified'),
      tip: t('PARAM_FieldWindow_CogMenu_Filter_By_Modified_TT'),
      checked: filter.modified,
      onselect: filter.toggle,
    }),
    ...row('-'),
    {
      label: t('PARAM_FieldWindow_CogMenu_Presentation'),
      items: [
        ...row(onOff('ParamEditor_Field_List_Enable_Field_Layouts', 'PARAM_FieldWindow_CogMenu_Display_Field_Layouts')),
        ...row(onOff('ParamEditor_Field_List_Display_Offsets', 'PARAM_FieldWindow_CogMenu_Display_Offset')),
        onOff('ParamEditor_Field_List_Display_Padding', 'PARAM_FieldWindow_CogMenu_Display_Padding'),
        onOff(
          'ParamEditor_Field_List_Display_Modified_Field_Bg',
          'PARAM_FieldWindow_CogMenu_Display_Modified_Background',
        ),
      ],
    },
    {
      label: t('PARAM_FieldWindow_CogMenu_Name_Display'),
      items: nameModes.map(([mode, text]) => ({
        label: t(text),
        tip: t(`${text}_TT`),
        checked: settings.ParamEditor_FieldNameMode === mode,
        onselect: () => set({ ParamEditor_FieldNameMode: mode }),
      })),
    },
    {
      label: t('PARAM_FieldWindow_CogMenu_Column_Display'),
      items: [
        onOff('Param_ShowVanillaColumn', 'PARAM_FieldWindow_CogMenu_Column_Display_Vanilla'),
        ...row(onOff('Param_ShowAuxColumn', 'PARAM_FieldWindow_CogMenu_Column_Display_Aux')),
      ],
    },
  ]
}

export interface FieldActions {
  pin: (change: PinChange) => void
  reset: (path: string) => void
  compare: (path: string | null) => void
  searchRows: (text: string) => void
  /** Shows how often each value is there. Left out when the settings hide it. */
  count?: (field: string) => void
  /** `Add` writes the field into the command palette; the others open it. */
  massEdit: (how: 'Add' | 'Palette' | 'Autofill', field: string) => void
  nameTarget: (path: string) => void
}

/** What the menu of a field has above the entries of every grid. */
export function fieldMenu(row: PropertyRow, panel: FieldsPanel, act: FieldActions): MenuItem[] {
  if (panel.isStay || row.widget.kind === 'Group') return []
  const { name } = row
  // They belong to the row, and aren't fields of the param
  const isField = name !== 'ID' && name !== 'Name'
  // A space ends the name of a field in a search
  const written = name.replaceAll(' ', '\\s')
  const pin = panel.pins.indexOf(name)
  const items: MenuItem[] = [
    {
      label: t('PARAM_FieldWindow_Context_Search_Header'),
      items: isField
        ? [
            {
              label: t('PARAM_FieldWindow_Context_Action_Add_to_Searchbar'),
              onselect: () => act.searchRows(`prop ${written} `),
            },
            {
              label: t('PARAM_FieldWindow_Context_Action_Search_NonDefault_Vals'),
              onselect: () => act.searchRows(`proprange ${written} 0.01 2147483647`),
            },
          ]
        : [
            {
              label: t('PARAM_FieldWindow_Context_Action_Add_to_Searchbar'),
              onselect: () => act.searchRows(`${name.toLowerCase()} `),
            },
          ],
    },
  ]
  const { count } = act
  const ofValue: MenuItem[] = [
    ...(isField
      ? [
          {
            label: t('PARAM_FieldWindow_Context_Action_Reset_to_Vanilla_Count', panel.resettable),
            disabled: panel.resettable === 0,
            onselect: () => act.reset(row.path),
          },
        ]
      : []),
    ...(count
      ? [{ label: t('PARAM_FieldWindow_Context_Action_View_Value_Distribution'), onselect: () => count(name) }]
      : []),
  ]
  if (ofValue.length) items.push({ label: t('PARAM_FieldWindow_Context_Value_Header'), items: ofValue })
  if (isField) {
    items.push({
      label: t('PARAM_FieldWindow_Context_Comparison_Name_Manipulation'),
      items: [
        {
          label: t('PARAM_FieldWindow_Context_Action_Set_Target_Field'),
          tip: t('PARAM_FieldWindow_Context_Action_Set_Target_Field_TT'),
          onselect: () => act.nameTarget(row.path),
        },
      ],
    })
    items.push({
      label: t('PARAM_FieldWindow_Context_Pin_Header'),
      items: [
        pin < 0
          ? {
              label: t('PARAM_FieldWindow_Context_Action_Pin'),
              onselect: () => act.pin({ kind: 'Pin', field: name }),
            }
          : {
              label: t('PARAM_FieldWindow_Context_Action_Unpin'),
              onselect: () => act.pin({ kind: 'Unpin', field: name }),
            },
        ...(pin > 0
          ? [
              {
                label: t('PARAM_FieldWindow_Context_Action_Pin_Up'),
                onselect: () => act.pin({ kind: 'Up', field: name }),
              },
            ]
          : []),
        ...(pin >= 0 && pin < panel.pins.length - 1
          ? [
              {
                label: t('PARAM_FieldWindow_Context_Action_Pin_Down'),
                onselect: () => act.pin({ kind: 'Down', field: name }),
              },
            ]
          : []),
        {
          label: t('PARAM_FieldWindow_Context_Action_Unpin_All'),
          tip: t('PARAM_FieldWindow_Context_Action_Unpin_All_TT'),
          disabled: !panel.pins.length,
          onselect: () => act.pin({ kind: 'Clear' }),
        },
        {
          label: t('PARAM_FieldWindow_Context_Action_Unpin_All_Params'),
          tip: t('PARAM_FieldWindow_Context_Action_Unpin_All_Params_TT'),
          onselect: () => act.pin({ kind: 'ClearAll' }),
        },
      ],
    })
  }
  items.push({
    label: t('PARAM_FieldWindow_Context_Comparison_Header'),
    items: [
      ...(isField
        ? [
            {
              label: t('PARAM_FieldWindow_Context_Action_Set_Compare_Field'),
              onselect: () => act.compare(row.path),
            },
          ]
        : []),
      {
        label: t('PARAM_FieldWindow_Context_Action_Clear_Compare_Field'),
        disabled: panel.compareField === null,
        onselect: () => act.compare(null),
      },
    ],
  })
  items.push({
    label: t('PARAM_FieldWindow_Context_MassEdit_Header'),
    items: [
      {
        label: t('PARAM_FieldWindow_Context_Action_Add_to_Palette'),
        tip: t('PARAM_FieldWindow_Context_Action_Add_to_Palette_TT'),
        onselect: () => act.massEdit('Add', name),
      },
      {
        label: t('PARAM_FieldWindow_Context_Action_View_Command_Palette'),
        tip: t('PARAM_FieldWindow_Context_Action_View_Command_Palette_TT'),
        onselect: () => act.massEdit('Palette', name),
      },
      {
        label: t('PARAM_FieldWindow_Context_AutoFill_Header'),
        tip: t('PARAM_FieldWindow_Context_AutoFill_TT'),
        onselect: () => act.massEdit('Autofill', name),
      },
    ],
  })
  return items
}
