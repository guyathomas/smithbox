import { callApp } from '$lib/api'
import { t } from '$lib/kit'
import type { GparamTransferKind } from '../../../bindings/ed-gparam/transfer'
import type { Settings } from '../../../bindings/sb-settings/settings'

/** The setting with what Paste does with each kind of data, and the names of its values in their order. */
const modes = {
  Gparam: { setting: 'GparamEditor_Transfer_File_Mode', names: ['File_ReplaceAll', 'File_Merge'] },
  Group: {
    setting: 'GparamEditor_Transfer_Group_Mode',
    names: ['Keyed_MatchKey', 'Keyed_AddMissing', 'Keyed_ReplaceSelected'],
  },
  Field: {
    setting: 'GparamEditor_Transfer_Field_Mode',
    names: ['Keyed_MatchKey', 'Keyed_AddMissing', 'Keyed_ReplaceSelected'],
  },
  Values: {
    setting: 'GparamEditor_Transfer_Values_Mode',
    names: ['Values_InsertAfter', 'Values_ReplaceSelection', 'Values_ReplaceById'],
  },
} as const satisfies Record<GparamTransferKind, { setting: keyof Settings; names: string[] }>

const kinds = Object.keys(modes) as GparamTransferKind[]
export const modeSettings = kinds.map((kind) => modes[kind].setting)
export type ModeSettings = Partial<Pick<Settings, (typeof modeSettings)[number]>>

export const modeOf = (kind: GparamTransferKind, settings: ModeSettings) => settings[modes[kind].setting] ?? 0

/** The mode that Paste uses from now on. */
export const saveMode = (kind: GparamTransferKind, mode: number) =>
  callApp('settings/set', { values: { [modes[kind].setting]: mode } })

const textOf = (kind: GparamTransferKind, mode: number) => `GPARAM_Transfer_Mode_${modes[kind].names[mode]}`
export const modeTip = (kind: GparamTransferKind, mode: number) => t(`${textOf(kind, mode)}_TT`)
export const modeOptions = (kind: GparamTransferKind) =>
  modes[kind].names.map((_, mode) => ({ value: String(mode), label: t(textOf(kind, mode)) }))

/** What Paste does with each kind, a line for each. */
export const describeModes = (settings: ModeSettings) =>
  kinds.map((kind) => `${t(`GPARAM_Transfer_Kind_${kind}`)}: ${t(textOf(kind, modeOf(kind, settings)))}`).join('\n')
