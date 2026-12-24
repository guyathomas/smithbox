import type { ListRow } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { keyText } from '$lib/shell'
import type { EmevdCatalog, EmevdInstruction, EmevdWrap } from '../../../bindings/ed-emevd/emevd_core'
import type { Settings } from '../../../bindings/sb-settings/settings'

export const settingKeys = [
  'EmevdEditor_File_List_Display_Aliases',
  'EmevdEditor_File_List_Truncate_Aliases',
  'EmevdEditor_File_List_Display_Event_Count',
  'EmevdEditor_Event_List_Display_Aliases',
  'EmevdEditor_Event_List_Truncate_Aliases',
  'EmevdEditor_Event_List_Display_Line_Count',
  'EmevdEditor_Properties_Display_Type_Column',
  'EmevdEditor_Structured_View',
  'EmevdEditor_Show_Arg_Names',
  'EmevdEditor_Show_Comments',
  'EmevdEditor_Inline_MustSub_Calls',
  'EmevdEditor_Allow_Unmodified_Save',
  'EmevdEditor_Allow_Automatic_Save',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
export type EmevdSettings = Partial<Pick<Settings, Key>>
export interface Switches {
  readonly values: EmevdSettings
  set: (values: EmevdSettings) => void
}

/** The text of an entry with the one for its tooltip, which has `_TT` at the end. */
const item = (key: string, onselect: () => void, more: Partial<MenuItem & object> = {}): MenuItem => ({
  label: t(key),
  tip: t(`${key}_TT`),
  onselect,
  ...more,
})

const onOff = ({ values, set }: Switches, key: Key, text: string, more: Partial<MenuItem & object> = {}): MenuItem =>
  item(text, () => set({ [key]: !values[key] }), { checked: values[key] ?? false, ...more })

/** The options of a list, under what `first` has. */
export function listCog(kind: 'File' | 'Event', settings: Switches, jump: (() => void) | undefined): MenuItem[] {
  const isFile = kind === 'File'
  const aliases = `EmevdEditor_${kind}_List_Display_Aliases` as const
  return [
    {
      label: t('EMEVD_Cog_Jump_To_Selection'),
      tip: t(`EMEVD_${kind}List_Jump_TT`),
      disabled: !jump,
      onselect: jump,
    },
    '-',
    onOff(
      settings,
      isFile ? 'EmevdEditor_File_List_Display_Event_Count' : 'EmevdEditor_Event_List_Display_Line_Count',
      `EMEVD_${kind}List_Show_Counts`,
    ),
    onOff(settings, aliases, `EMEVD_${kind}List_Show_Aliases`),
    onOff(settings, `EmevdEditor_${kind}_List_Truncate_Aliases`, 'EDITOR_Alias_Truncate', {
      disabled: !settings.values[aliases],
    }),
  ]
}

export const saveSettings = (settings: Switches): MenuItem[] =>
  (['Allow_Unmodified_Save', 'Allow_Automatic_Save'] as const).map((key) =>
    onOff(settings, `EmevdEditor_${key}`, `EDITOR_Menubar_${key}`),
  )

export const typeColumn = (settings: Switches): MenuItem[] => [
  onOff(settings, 'EmevdEditor_Properties_Display_Type_Column', 'EMEVD_Properties_Show_Type_Column'),
]

export interface EventActions {
  create: () => void
  duplicate: () => void
  changeId: () => void
  remove: () => void
}

/** Of the selected event. */
export const eventItems = (has: { file: boolean; event: boolean }, act: EventActions): MenuItem[] => [
  item('EMEVD_Event_New', act.create, { disabled: !has.file }),
  item('EMEVD_Event_Duplicate', act.duplicate, { disabled: !has.event }),
  item('EMEVD_Event_Change_Id', act.changeId, { disabled: !has.event }),
  '-',
  item('EMEVD_Event_Delete', act.remove, { disabled: !has.event, danger: true }),
]

export const aliasOf = (row: ListRow) => row.cells[1] ?? ''

export interface BlockActions {
  step: (down: boolean) => void
  copy: () => void
  cut: () => void
  paste: () => void
  duplicate: () => void
  remove: () => void
  wrap: (instruction: { bank: number; id: number }) => void
}

export interface CanDo {
  /** Lines are selected. */
  lines: boolean
  /** Something was copied, and there is an event for it. */
  paste: boolean
  /** The selected lines can go into a new block. */
  wrap: boolean
}

const wrapItems = ({ classes }: EmevdCatalog, wrap: EmevdWrap, act: BlockActions): MenuItem[] =>
  classes
    .map(({ bank, name, instructions }) => ({
      bank,
      name,
      instructions: instructions.filter((instruction: EmevdInstruction) => instruction.wraps === wrap),
    }))
    .filter(({ instructions }) => instructions.length)
    .flatMap(({ bank, name, instructions }, at): MenuItem[] => [
      ...(at ? ['-' as const] : []),
      { heading: name },
      ...instructions.map(({ id, key, name }) => ({
        label: name,
        shortcut: key,
        onselect: () => act.wrap({ bank, id }),
      })),
    ])

/** In the menu of the blocks and in the Edit menu. */
export function blockItems(can: CanDo, catalog: EmevdCatalog | undefined, act: BlockActions): MenuItem[] {
  const disabled = !can.lines
  return [
    {
      label: t('EMEVD_Edit_Op_Up'),
      shortcut: keyText('Reorder_Up'),
      disabled,
      onselect: () => act.step(false),
    },
    {
      label: t('EMEVD_Edit_Op_Down'),
      shortcut: keyText('Reorder_Down'),
      disabled,
      onselect: () => act.step(true),
    },
    '-',
    { label: t('EMEVD_Edit_Op_Copy'), shortcut: keyText('Copy'), disabled, onselect: act.copy },
    { label: t('EMEVD_Edit_Op_Cut'), disabled, onselect: act.cut },
    { label: t('EMEVD_Edit_Op_Paste'), shortcut: keyText('Paste'), disabled: !can.paste, onselect: act.paste },
    { label: t('EMEVD_Edit_Op_Duplicate'), shortcut: keyText('Duplicate'), disabled, onselect: act.duplicate },
    '-',
    {
      label: t('EMEVD_Edit_Op_Wrap_Menu'),
      tip: t('EMEVD_Edit_Op_Wrap_TT'),
      disabled: disabled || !catalog || (!can.wrap && t('EMEVD_Edit_Wrap_Not_Adjacent')),
      items: catalog
        ? [
            { label: t('EMEVD_Edit_Op_Wrap_Skip'), items: wrapItems(catalog, 'Skip', act) },
            { label: t('EMEVD_Edit_Op_Wrap_Goto'), items: wrapItems(catalog, 'Goto', act) },
          ]
        : [],
    },
    '-',
    {
      label: t('EMEVD_Edit_Op_Delete'),
      tip: t('EMEVD_Edit_Op_Delete_TT'),
      shortcut: keyText('Delete'),
      disabled,
      danger: true,
      onselect: act.remove,
    },
  ]
}

export interface ScriptActions {
  /** Undefined: there is nowhere to go back to. */
  back: (() => void) | undefined
  /** Undefined: nothing is searched. */
  goTo: (() => void) | undefined
  /** Undefined: no event is shown as blocks. */
  collapse: ((all: boolean) => void) | undefined
}

/** Only Dark Souls II has events that do one thing for a call. */
const toggles = (settings: Switches, hasMustSub: boolean): MenuItem[] => [
  onOff(settings, 'EmevdEditor_Structured_View', 'EMEVD_View_Toggle_Structured'),
  onOff(settings, 'EmevdEditor_Show_Arg_Names', 'EMEVD_View_Toggle_Arg_Names'),
  onOff(settings, 'EmevdEditor_Show_Comments', 'EMEVD_Comments_Toggle'),
  ...(hasMustSub ? [onOff(settings, 'EmevdEditor_Inline_MustSub_Calls', 'EMEVD_View_Toggle_Inline_MustSub')] : []),
]

const collapsing = ({ collapse }: ScriptActions): MenuItem[] => [
  item('EMEVD_View_Collapse_All', () => collapse?.(true), { disabled: !collapse }),
  item('EMEVD_View_Expand_All', () => collapse?.(false), { disabled: !collapse }),
]

export const scriptCog = (settings: Switches, hasMustSub: boolean, act: ScriptActions): MenuItem[] => [
  item('EMEVD_Script_Back', () => act.back?.(), { disabled: !act.back }),
  item('EMEVD_Filter_Go_To', () => act.goTo?.(), { disabled: !act.goTo }),
  ...collapsing(act),
  '-',
  ...toggles(settings, hasMustSub),
]

export const viewItems = (settings: Switches, hasMustSub: boolean, act: ScriptActions): MenuItem[] => [
  ...toggles(settings, hasMustSub),
  '-',
  ...collapsing(act),
]
