import { expect, test } from 'vitest'
import { projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { folderOf } from './folder'
import { mergeFromFile } from './from-file'

setTexts({})

test('the picker keeps the root of a drive or file system', () => {
  expect(folderOf('/sea.json')).toBe('/')
  expect(folderOf('C:\\sea.json')).toBe('C:\\')
  expect(folderOf('C:/sea.json')).toBe('C:/')
  expect(folderOf('\\\\server\\share\\sea.json')).toBe('\\\\server\\share')
})

test('Merge from File starts in the panel’s last directory and remembers a loose FX selection', async () => {
  const path = 'D:\\f0000001.fxr.dcx'
  const mock = mockBackend({
    'settings/get': () => ({ FxEditor_Merge_Last_Folder: 'C:\\previous' }),
    'settings/set': () => null,
    'platform/pick-file': () => path,
    'fx/merge/clear': () => null,
    'fx/merge/analyse': () => null,
  } as MockHandlers)
  const action = mergeFromFile(projectApi(71), { view: 2 }, 'fx', 'FxEditor', 'FX_Merge_From_File_Action', [
    'fxr',
    'dcx',
  ])
  if (action !== '-' && 'onselect' in action) action.onselect?.()
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  await expect.poll(() => sent('fx/merge/analyse')).toMatchObject([{ view: 2, from: { kind: 'File', path } }])
  expect(sent('platform/pick-file')).toMatchObject([{ folder: 'C:\\previous' }])
  expect(sent('settings/set')).toEqual([
    { values: { FxEditor_Merge_Last_Folder: 'D:\\', FxEditor_Merge_Source_Type: 3 } },
  ])
})
