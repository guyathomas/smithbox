/** What the fields of an argument send (`EmevdArgEditor.cs`). */
import type { ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import type { EmevdNewValue } from '../../../bindings/ed-emevd/emevd_core'
import type { EmevdArgProperties } from '../../../bindings/ed-emevd/ui'
import { bytesOf, wholeOf } from './format'

const refused = (key: string, ...args: (string | number)[]) => new Error(t(key, ...args))

export function newValue(arg: Pick<EmevdArgProperties, 'type' | 'range'>, text: string): EmevdNewValue {
  if (arg.type === 'f32') {
    const value = Number(text.trim().replace(',', '.'))
    if (!text.trim() || !Number.isFinite(value)) throw refused('EMEVD_Edit_Not_A_Number', text)
    return { Float: value }
  }
  const value = wholeOf(text)
  if (value === undefined) throw refused('EMEVD_Edit_Not_A_Number', text)
  const { least, most } = arg.range!
  if (value < least || value > most) throw refused('EMEVD_Edit_Out_Of_Range', value, least, most)
  return { Int: value }
}

/** All bytes of a line that no layout decodes. */
export function newBytes(raw: string, text: string): EmevdNewValue {
  const bytes = bytesOf(text)
  if (!bytes) throw refused('EMEVD_Edit_Hex_Invalid', text)
  const length = raw.replace(/\s/g, '').length / 2
  if (bytes.length !== length) throw refused('EMEVD_Edit_Raw_Length', length)
  return { Bytes: bytes }
}

export const setValue = (api: ProjectApi, view: number, line: number, offset: number, value: EmevdNewValue) =>
  api.call('emevd/args/set', { view, changes: [{ line, offset, value }] })
