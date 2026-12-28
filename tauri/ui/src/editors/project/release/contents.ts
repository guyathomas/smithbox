import { t } from '$lib/kit'
import type { ReleaseEntry } from '../../../bindings/ed-project/release'

export function label(key: string, ...args: (string | number)[]) {
  return t('PROJECT_Release_' + key, ...args)
}

export function size(value: string) {
  const units = ['B', 'KB', 'MB', 'GB']
  let count = Number(value)
  let unit = 0
  while (count >= 1024 && unit < units.length - 1) {
    count /= 1024
    unit++
  }
  return Number(count.toFixed(2)) + ' ' + units[unit]
}

const reasons = {
  HiddenData: 'Hidden',
  Backup: 'Backup',
  UnpackedFolder: 'Unpacked',
  SerializedCopy: 'Serialized',
  Archive: 'Archive',
  SystemFile: 'System',
  ProjectFile: 'Project_File',
  Link: 'Link',
}

export function reason(row: ReleaseEntry) {
  if (row.reason === 'None') return ''
  if (row.reason === 'UserPattern') return label('Reason_Pattern', row.pattern)
  return label('Reason_' + reasons[row.reason])
}
