/** The menus of the lists, and what is in the Edit menu. */
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { KeybindId } from '../../../bindings/sb-settings/settings'
import type { ModelSettings } from './shared.svelte'

interface More {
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

const onOff = (
  { values, set }: ModelSettings,
  key: Exclude<keyof ModelSettings['values'], 'ModelEditor_History_Parked_Limit'>,
  text: string,
  tip = `${text}_TT`,
) => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  onselect: () => set({ [key]: !values[key] }),
})

export function filesCog(settings: ModelSettings): MenuItem[] {
  const waits = settings.values.ModelEditor_ModelSourceList_RequireDoubleClick ?? false
  const style = (text: string, wanted: boolean): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: waits === wanted,
    onselect: () => settings.set({ ModelEditor_ModelSourceList_RequireDoubleClick: wanted }),
  })
  return [
    {
      label: t('MODEL_SourceList_Toggle_Load_Mode'),
      items: [
        style('MODEL_SourceList_Toggle_Load_Mode_Select', false),
        style('MODEL_SourceList_Toggle_Load_Mode_Double_Click', true),
      ],
    },
    {
      label: t('MODEL_SourceList_Menu_Header'),
      items: [
        onOff(
          settings,
          'ModelEditor_Containers_IncludeAliasInSearch',
          'MODEL_Editor_Container_Include_Alias_in_Search',
        ),
        '-',
        onOff(settings, 'ModelEditor_Source_List_Display_Aliases', 'EDITOR_Alias_Display'),
        onOff(settings, 'ModelEditor_Source_List_Truncate_Aliases', 'EDITOR_Alias_Truncate'),
      ],
    },
  ]
}

export const modelsCog = (settings: ModelSettings): MenuItem[] => [
  onOff(settings, 'ModelEditor_Files_AutoLoadFirstEntry', 'MODEL_Editor_Files_AutoSelect_First'),
]

export const contentsCog = (
  settings: ModelSettings,
  show: (visible: boolean) => void,
  /** Nothing without a viewport */
  refresh: (() => void) | undefined,
  disabled: boolean,
): MenuItem[] => [
  item('MODEL_Contents_Toggle_Show_All', () => show(true), { tip: t('MODEL_Contents_Toggle_Show_All_TT'), disabled }),
  item('MODEL_Contents_Toggle_Hide_All', () => show(false), { tip: t('MODEL_Contents_Toggle_Hide_All_TT'), disabled }),
  item('MODEL_Contents_Refresh_Viewport', () => refresh?.(), {
    tip: t('MODEL_Editor_Viewport_Refresh_TT'),
    disabled: disabled || !refresh,
  }),
  '-',
  {
    label: t('MODEL_Contents_Model_Contents_List_Menu'),
    items: [
      onOff(settings, 'ModelEditor_Contents_Auto_Open_Tree', 'MODEL_Contents_OpenTreeNodes'),
      onOff(
        settings,
        'ModelEditor_Contents_Node_Hierarchy',
        'MODEL_Contents_Display_Node_Hierarchy',
        'MODEL_Contents_Node_Hierarchy_TT',
      ),
      onOff(
        settings,
        'ModelEditor_Contents_NodeNameInMeshEntry',
        'MODEL_Editor_Contents_Display_Node_Name_in_Mesh_Entry',
      ),
      onOff(settings, 'ModelEditor_Vanilla_Highlight', 'MODEL_Vanilla_Highlight'),
    ],
  },
]

/** In the File menu. */
export const saveSettings = (settings: ModelSettings, check: (() => void) | undefined): MenuItem[] => [
  onOff(settings, 'ModelEditor_Allow_Unmodified_Save', 'EDITOR_Menubar_Allow_Unmodified_Save'),
  onOff(settings, 'ModelEditor_Allow_Automatic_Save', 'EDITOR_Menubar_Allow_Automatic_Save'),
  '-',
  onOff(settings, 'ModelEditor_SaveCheck_Enabled', 'MODEL_SaveCheck_Menu_Enabled'),
  {
    ...onOff(settings, 'ModelEditor_SaveCheck_Stop_On_Warnings', 'MODEL_SaveCheck_Menu_Stop_On_Warnings'),
    disabled: !settings.values.ModelEditor_SaveCheck_Enabled,
  },
  item('MODEL_SaveCheck_Menu_Check_Now', () => check?.(), {
    tip: t('MODEL_SaveCheck_Menu_Check_Now_TT'),
    disabled: !check,
  }),
]

export type Place = 'up' | 'down' | 'top' | 'bottom'

/** What the menus and the keys do to the selected objects. */
export interface Actions {
  add: (what: 'dummy' | 'bone' | 'material') => void
  duplicate: () => void
  remove: () => void
  move: (to: Place) => void
  jump: () => void
}

export const places = [
  { to: 'up', key: 'Reorder_Up' },
  { to: 'down', key: 'Reorder_Down' },
  { to: 'top', key: 'Reorder_Top' },
  { to: 'bottom', key: 'Reorder_Bottom' },
] as const satisfies readonly { to: Place; key: KeybindId }[]

export const addMenu = ({ add }: Actions, disabled: boolean): MenuItem => ({
  label: t('MODEL_Tools_Action_Add_Title'),
  disabled,
  items: (
    [
      ['MODEL_Tools_Action_Add_Dummy', 'dummy'],
      ['MODEL_Tools_Action_Add_Bone', 'bone'],
      ['MODEL_Tools_Action_Add_Material', 'material'],
    ] as const
  ).map(([text, what]) => item(text, () => add(what), { tip: t(`${text}_TT`) })),
})

/** `selected` is how many objects there are to change. */
export function editItems(actions: Actions, selected: number): MenuItem[] {
  const none = selected ? false : t('MODEL_Tools_Log_No_Object_Selected')
  // Rust says so too, when a key is pressed
  const one = none || (selected > 1 && t('MODEL_Action_Order_Map_Object_Error'))
  return [
    item('MODEL_Tools_Action_Duplicate_Title', actions.duplicate, {
      tip: t('MODEL_Tools_Action_Duplicate_Menu_TT'),
      disabled: none,
      shortcut: 'Duplicate',
    }),
    item('MODEL_Tools_Action_Delete_Title', actions.remove, {
      tip: t('MODEL_Tools_Action_Delete_Menu_TT'),
      disabled: none,
      danger: true,
      shortcut: 'Delete',
    }),
    '-',
    ...places.map(({ to, key }) => {
      const text = `MODEL_Tools_Action_${key}`
      const tip = t(`${text}_Context_TT`, keyText(key) ?? '')
      return item(`${text}_Title`, () => actions.move(to), { tip, disabled: one, shortcut: key })
    }),
  ]
}

export function propertiesCog(settings: ModelSettings): MenuItem[] {
  const isCommunity = settings.values.ModelEditor_Properties_Enable_Commmunity_Names ?? false
  const naming = (text: string, wanted: boolean): MenuItem => ({
    label: t(text),
    tip: t(`${text}_TT`),
    checked: isCommunity === wanted,
    onselect: () => settings.set({ ModelEditor_Properties_Enable_Commmunity_Names: wanted }),
  })
  return [
    {
      label: t('MODEL_Properties_List_Name_Display_Menu'),
      items: [
        naming('MODEL_Properties_Name_Display_Internal', false),
        naming('MODEL_Properties_Name_Display_Community', true),
      ],
    },
    {
      label: t('MODEL_Properties_List_Menu'),
      items: [
        onOff(settings, 'ModelEditor_Properties_Enable_Type_Column', 'MODEL_Properties_Toggle_Type_Col'),
        onOff(settings, 'ModelEditor_Properties_Enable_Mesh_Fields', 'MODEL_PropertyView_Mesh_Data_Toggle'),
        onOff(settings, 'ModelEditor_Properties_Auto_Open_Tree', 'MODEL_PropertyView_TreeState_Open'),
      ],
    },
  ]
}
