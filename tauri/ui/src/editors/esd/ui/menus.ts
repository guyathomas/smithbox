import type { EsdBlockEdit, EsdChoice, EsdCommandPlace, EsdDetails } from '../../../bindings/ed-esd/ui'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'

export const settingKeys = [
  'EsdEditor_File_List_Display_Counts',
  'EsdEditor_File_List_Display_Aliases',
  'EsdEditor_File_List_Truncate_Aliases',
  'EsdEditor_Machine_List_Display_State_Count',
  'EsdEditor_Machine_List_Display_Call_Count',
  'EsdEditor_Machine_List_Display_Aliases',
  'EsdEditor_Machine_List_Truncate_Aliases',
  'EsdEditor_Code_View',
  'EsdEditor_Show_Comments',
  'EsdEditor_States_Display_Id_Names',
  'EsdEditor_Properties_Display_Bytecode',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
export type EsdSettings = Partial<Pick<Settings, Key>>
export interface Switches {
  readonly values: EsdSettings
  set: (values: EsdSettings) => void
}
type More = Partial<MenuItem & object>

/** The text of an entry with the one for its tooltip, which has `_TT` at the end. */
export const item = (key: string, onselect: () => void, more: More = {}): MenuItem => ({
  label: t(key),
  tip: t(`${key}_TT`),
  onselect,
  ...more,
})
const plain = (key: string, onselect: () => void, more: More = {}): MenuItem => ({ label: t(key), onselect, ...more })

export const onOff = ({ values, set }: Switches, key: Key, text: string, more: More = {}): MenuItem =>
  item(text, () => set({ [key]: !values[key] }), { checked: values[key] ?? false, ...more })

const jumpItem = (kind: 'File' | 'Machine', jump: (() => void) | undefined): MenuItem => ({
  label: t('ESD_Cog_Jump_To_Selection'),
  tip: t(`ESD_${kind}List_Jump_TT`),
  disabled: !jump,
  onselect: jump,
})
const aliasItems = (kind: 'File' | 'Machine', settings: Switches): MenuItem[] => {
  const aliases = `EsdEditor_${kind}_List_Display_Aliases` as const
  return [
    onOff(settings, aliases, `ESD_${kind}List_Show_Aliases`),
    onOff(settings, `EsdEditor_${kind}_List_Truncate_Aliases`, 'EDITOR_Alias_Truncate', {
      disabled: !settings.values[aliases],
    }),
  ]
}
export const fileCog = (settings: Switches, jump: (() => void) | undefined): MenuItem[] => [
  jumpItem('File', jump),
  '-',
  onOff(settings, 'EsdEditor_File_List_Display_Counts', 'ESD_FileList_Show_Counts'),
  ...aliasItems('File', settings),
]
export const machineCog = (settings: Switches, jump: (() => void) | undefined): MenuItem[] => [
  jumpItem('Machine', jump),
  '-',
  onOff(settings, 'EsdEditor_Machine_List_Display_State_Count', 'ESD_MachineList_Show_State_Counts'),
  onOff(settings, 'EsdEditor_Machine_List_Display_Call_Count', 'ESD_MachineList_Show_Call_Counts'),
  ...aliasItems('Machine', settings),
]

/** What the States window shows. Also in the View menu. */
export const viewItems = (settings: Switches): MenuItem[] => [
  onOff(settings, 'EsdEditor_Code_View', 'ESD_Code_Toggle'),
  onOff(settings, 'EsdEditor_Show_Comments', 'ESD_Comments_Toggle'),
  onOff(settings, 'EsdEditor_States_Display_Id_Names', 'ESD_Id_Names_Toggle'),
]

export interface BlockActions {
  edit: (edit: EsdBlockEdit) => void
  /** Asks for the command to add. */
  addCommand: (place: EsdCommandPlace) => void
  /** Edits the test, or an argument, as text. */
  editText: (arg: number | null) => void
}

/** A block that a menu is about, with what is known of it by now: that it can't be done is also said when it is tried. */
export interface OfBlock {
  kind: 'State' | 'Command' | 'Condition'
  isDes: boolean
  details: EsdDetails | undefined
  /** The arguments of a command: names, and their values as text. */
  args: { name: string; text: string }[]
  machines: EsdChoice[]
}

const keys = (key: Parameters<typeof keyText>[0]) => ({ shortcut: keyText(key) })

function stateItems({ isDes, details, machines }: OfBlock, act: BlockActions): MenuItem[] {
  const of = details?.kind === 'State' ? details : undefined
  const { edit, addCommand } = act
  const refused = (why: string | null | undefined): More => (why ? { disabled: why } : {})
  return [
    item('ESD_Edit_Add_State', () => edit({ kind: 'AddState' })),
    plain('ESD_Edit_Duplicate_State', () => edit({ kind: 'Duplicate' }), keys('Duplicate')),
    plain('ESD_Edit_Delete_State', () => edit({ kind: 'Delete' }), {
      ...keys('Delete'),
      danger: true,
      ...refused(of?.deleteRefusal),
    }),
    '-',
    item('ESD_Edit_Insert_State_After', () => edit({ kind: 'InsertStateAfter' })),
    item('ESD_Edit_Add_Branch', () => edit({ kind: 'AddBranch' }), refused(of?.branchRefusal)),
    ...(isDes
      ? []
      : [
          item('ESD_Edit_Insert_Call', () => {}, {
            onselect: undefined,
            items: machines.map(({ id, label }) => ({
              label,
              onselect: () => edit({ kind: 'InsertCall', machine: id }),
            })),
          }),
        ]),
    item('ESD_Edit_Remove_Step', () => edit({ kind: 'RemoveStep' }), refused(of?.removeRefusal)),
    '-',
    item('ESD_Edit_Add_Transition', () => edit({ kind: 'AddTransition' })),
    plain('ESD_Edit_Add_Entry', () => addCommand('Entry')),
    ...(isDes ? [] : [plain('ESD_Edit_Add_While', () => addCommand('During'))]),
    plain('ESD_Edit_Add_Exit', () => addCommand('Exit')),
  ]
}

const editing = ({ edit }: BlockActions, isFirst: boolean, isLast: boolean): MenuItem[] => [
  plain('ESD_Edit_Duplicate', () => edit({ kind: 'Duplicate' }), keys('Duplicate')),
  plain('ESD_Edit_Delete', () => edit({ kind: 'Delete' }), { ...keys('Delete'), danger: true }),
  plain('ESD_Edit_Move_Up', () => edit({ kind: 'MoveUp' }), { ...keys('Reorder_Up'), disabled: isFirst }),
  plain('ESD_Edit_Move_Down', () => edit({ kind: 'MoveDown' }), { ...keys('Reorder_Down'), disabled: isLast }),
]

function commandItems({ details, args }: OfBlock, act: BlockActions): MenuItem[] {
  const of = details?.kind === 'Command' ? details : undefined
  return [
    ...editing(act, of?.isFirst ?? false, of?.isLast ?? false),
    item('ESD_Text_Edit_Arg', () => {}, {
      onselect: undefined,
      disabled: !args.length,
      items: args.map(({ name, text }, index) => ({
        label: `${name}: ${text}`,
        shortcut: index ? undefined : 'F2',
        onselect: () => act.editText(index),
      })),
    }),
    '-',
    plain('ESD_Edit_Insert_After', () => act.addCommand('Behind')),
  ]
}

function conditionItems({ isDes, details }: OfBlock, act: BlockActions): MenuItem[] {
  const of = details?.kind === 'Condition' ? details : undefined
  const { edit } = act
  const shared = of?.shared ?? 1
  return [
    ...editing(act, of?.isFirst ?? false, of?.isLast ?? false),
    ...(shared > 1
      ? [
          plain('ESD_Edit_Make_Unique', () => edit({ kind: 'MakeUnique' }), {
            tip: t('ESD_Edit_Make_Unique_TT', shared),
          }),
        ]
      : []),
    '-',
    item('ESD_Text_Edit_Test', () => act.editText(null), { shortcut: 'F2' }),
    plain('ESD_Edit_Set_Always', () => edit({ kind: 'SetAlways' })),
    item('ESD_Edit_Set_Never', () => edit({ kind: 'SetNever' })),
    ...(of && of.target !== null && of.subconditions.length
      ? [plain('ESD_Edit_Clear_Target', () => edit({ kind: 'SetTarget', state: null }))]
      : []),
    '-',
    item('ESD_Edit_Add_Subcondition', () => edit({ kind: 'AddSubcondition' }), {
      disabled: isDes && of?.canHoldConditions === false && t('ESD_Des_Subcondition_Refused_TT'),
    }),
    plain('ESD_Edit_Add_Pass', () => act.addCommand('Pass'), {
      disabled: isDes && of?.canHoldCommands === false && t('ESD_Des_Pass_Refused_TT'),
    }),
  ]
}

export function blockItems(of: OfBlock, act: BlockActions): MenuItem[] {
  if (of.kind === 'State') return stateItems(of, act)
  return of.kind === 'Command' ? commandItems(of, act) : conditionItems(of, act)
}
