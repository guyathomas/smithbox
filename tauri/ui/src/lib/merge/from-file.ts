import { callApp, platform, type ProjectApi } from '$lib/api'
import { t, type MenuItem } from '$lib/kit'
import { openTool, report } from '$lib/shell'
import { editorForm } from './forms.svelte'
import { folderOf, startIn, type MergePrefix } from './folder'
import type { FileMergeEditor } from './types'

/** File and Edit menu commands pick a file and begin the same analysis as the Merge panel. */
export function mergeFromFile(
  api: ProjectApi,
  view: { readonly view: number },
  editor: FileMergeEditor,
  prefix: MergePrefix,
  key: string,
  extensions: string[],
): MenuItem {
  const label = t(key)
  async function pick() {
    const origin = view.view
    const form = editorForm(api.id, editor, origin)
    const lastKey = `${prefix}_Merge_Last_Folder` as const
    const start = await startIn(lastKey, `${editor}-merge-file`)
    if (view.view !== origin || editorForm(api.id, editor, origin) !== form) return
    const path = await platform.pickFile({
      title: label,
      ...start,
      filters: [{ name: extensions.join(', ').toUpperCase(), extensions }],
    })
    if (path === null || view.view !== origin || editorForm(api.id, editor, origin) !== form) return
    const transfer =
      (editor === 'gparam' && /\.json$/i.test(path)) || (editor === 'fx' && /\.(fxr|ffx)(\.dcx)?$/i.test(path))
    const sourceKey = `${prefix}_Merge_Source_Type` as const
    const conflictKey = `${prefix}_Merge_Conflict_Mode` as const
    const removeKey = `${prefix}_Merge_Include_Removals` as const
    const folder = folderOf(path)
    const keys = [conflictKey, removeKey, 'TimeActEditor_Merge_Include_Clips'] as const
    const values = await callApp('settings/get', { keys: [...keys] })
    await callApp('settings/set', { values: { [sourceKey]: transfer ? 3 : 2, [lastKey]: folder } })
    if (view.view !== origin || editorForm(api.id, editor, origin) !== form) return
    const modes = ['KeepMine', 'TakeTheirs', 'AskEach'] as const
    form.analysing.cancel()
    await api.call(`${editor}/merge/clear`, { view: origin })
    if (view.view !== origin || editorForm(api.id, editor, origin) !== form) return
    form[transfer ? 'transfer' : 'file'] = path
    form.messages = []
    form.group = undefined
    form.round++
    openTool(`${editor}/merge`)
    await form.analysing.run((options) =>
      api.startTask(
        `${editor}/merge/analyse`,
        {
          view: origin,
          from: { kind: 'File', path },
          conflicts: modes[values[conflictKey] ?? 0] ?? 'KeepMine',
          removals: values[removeKey] ?? false,
          additions: true,
          clips: values.TimeActEditor_Merge_Include_Clips ?? true,
        },
        options,
      ),
    )
  }
  return { label, tip: t(`${key}_TT`), onselect: () => void pick().catch(report) }
}
