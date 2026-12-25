import { t, type MenuItem } from '$lib/kit'
import type { LuaBinderKind } from '../../../bindings/ed-lua/editor'
import type { Settings } from '../../../bindings/sb-settings/settings'
import type { Asked } from './Dialogs.svelte'

export const settingKeys = [
  'LuaEditor_File_List_Display_Users',
  'LuaEditor_File_List_Display_Aliases',
  'LuaEditor_File_List_Truncate_Aliases',
  'LuaEditor_Show_Line_Numbers',
  'LuaEditor_Readable_Names',
  'LuaEditor_Compile_On_Save',
] as const satisfies readonly (keyof Settings)[]
type Key = (typeof settingKeys)[number]
export interface Switches {
  readonly values: Partial<Pick<Settings, Key>>
  set: (values: Partial<Pick<Settings, Key>>) => void
}

const onOff = ({ values, set }: Switches, key: Key, text: string, tip: string, disabled = false): MenuItem => ({
  label: t(text),
  tip: t(tip),
  checked: values[key] ?? false,
  disabled,
  onselect: () => set({ [key]: !values[key] }),
})

export const fileCog = (settings: Switches, create: () => void, jump: (() => void) | undefined): MenuItem[] => [
  { label: t('LUA_Struct_New'), tip: t('LUA_FileList_New_TT'), onselect: create },
  {
    label: t('LUA_FileList_Go_To_Selection'),
    tip: t('LUA_FileList_Go_To_Selection_TT'),
    disabled: !jump,
    onselect: jump,
  },
  '-',
  onOff(settings, 'LuaEditor_File_List_Display_Users', 'LUA_View_Users', 'LUA_View_Users_TT'),
  onOff(settings, 'LuaEditor_File_List_Display_Aliases', 'EDITOR_Alias_Display', 'EDITOR_Alias_Display_TT'),
  onOff(
    settings,
    'LuaEditor_File_List_Truncate_Aliases',
    'EDITOR_Alias_Truncate',
    'EDITOR_Alias_Truncate_TT',
    !settings.values.LuaEditor_File_List_Display_Aliases,
  ),
]

export const scriptSettings = (settings: Switches): MenuItem[] => [
  onOff(settings, 'LuaEditor_Show_Line_Numbers', 'LUA_View_Line_Numbers', 'LUA_Script_Line_Numbers_TT'),
  onOff(settings, 'LuaEditor_Readable_Names', 'LUA_View_Readable_Names', 'LUA_View_Readable_Names_TT'),
  onOff(settings, 'LuaEditor_Compile_On_Save', 'LUA_Edit_Compile_On_Save', 'LUA_Edit_Compile_On_Save_TT'),
]

/** Several scripts, each with a goal of its own. */
const holdsManyGoals = (kind: LuaBinderKind) => kind === 'Map' || kind === 'Common'
const isGoalScript = (kind: LuaBinderKind) => kind === 'Battle' || kind === 'Logic'

/** The binder that a new script goes into: that of a map. Otherwise it gets its own. */
const newItem = (binder: { name: string; kind: LuaBinderKind }, create: () => void): MenuItem => ({
  label: t('LUA_Struct_New'),
  tip: binder.kind === 'Map' ? t('LUA_Struct_New_Into_TT', binder.name) : t('LUA_Struct_New_TT'),
  onselect: create,
})

export const binderItems = (binder: { name: string; kind: LuaBinderKind }, ask: (what: Asked) => void): MenuItem[] => [
  newItem(binder, () => ask('new')),
]

/** `refusal`: why the script can't be deleted. */
export const scriptItems = (
  binder: { name: string; kind: LuaBinderKind },
  script: { kind: LuaBinderKind; refusal: string | null | undefined },
  ask: (what: Asked) => void,
): MenuItem[] => [
  newItem(binder, () => ask('new')),
  {
    label: t('LUA_Struct_Duplicate'),
    tip: t('LUA_Struct_Duplicate_TT'),
    disabled: isGoalScript(script.kind) ? false : t('LUA_Struct_Not_Goal_Script'),
    onselect: () => ask('copy'),
  },
  {
    label: t('LUA_Struct_Delete'),
    tip: t('LUA_Delete_TT'),
    disabled: script.refusal || false,
    danger: true,
    onselect: () => ask('delete'),
  },
]
