import { callApp } from '$lib/api'

/** Each editor remembers one directory across its file, folder, transfer and menu actions. */
export type MergePrefix = 'GparamEditor' | 'TimeActEditor' | 'EmevdEditor' | 'EsdEditor' | 'FxEditor'
export type FolderSetting = `${MergePrefix}_Merge_Last_Folder`

/** A named place would take precedence over the preference in the native dialog. */
export async function startIn(key: FolderSetting | undefined, place: string) {
  if (!key) return { place }
  const values = await callApp('settings/get', { keys: [key] })
  return { folder: values[key] }
}

/** Keep the root separator of Unix paths and Windows volumes. */
export function folderOf(path: string) {
  const slash = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  if (slash < 0) return ''
  return path.slice(0, slash === 0 || (slash === 2 && path[1] === ':') ? slash + 1 : slash)
}
