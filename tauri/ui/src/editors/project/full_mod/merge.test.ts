import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { shell } from '$lib/shell'
import type { FullModState } from '../../../bindings/ed-tools/full_mod'
import type { ParamResolution } from '../../../bindings/ed-param/merge'
import Panel from './Panel.test.svelte'
import Gate from './Gate.svelte'

setTexts({
  PROJECT_Tab_Loading_Title: 'Loading {0}',
  PROJECT_Tools_No_Selected_Project: 'Select a project',
  PROJECT_Tools_Project_Merge_Requires_Param_Editor: 'Enable Param',
  PARAM_ProjectMerge_Source: 'Folder {0}',
  PARAM_ProjectMerge_Output_Folder: 'Destination',
  PARAM_ProjectMerge_Select_Path: 'Choose folder',
  PARAM_ProjectMerge_Analyze_Mod_Folders: 'Analyse folders',
  PARAM_ProjectMerge_Build_Merge: 'Build',
  PARAM_ProjectMerge_Merged_Mod: 'Wrote {0}',
  PARAM_AutoMerge_ConflictResolution_UseLater: 'Take later',
  PARAM_AutoMerge_ConflictTable_Resolution: 'Resolve',
  PARAM_AutoMerge_Summary_Conflicts_Resolved_Unresolved: '{2} unresolved',
})

test('shows the pending project while its Param Editor is opening', async () => {
  const configuration = {
    guid: 'mine',
    name: 'My mod',
    projectPath: '',
    dataPath: '',
    folderTag: '',
    enableExternalMaterialData: false,
    editors: [],
  }
  const previous = { projects: shell.projects, loading: shell.loading, selected: shell.selected, open: shell.open }
  const id = 107
  const previousState = shell.editorStates.get(id)
  try {
    shell.editorStates.delete(id)
    shell.projects = [{ configuration, game: 0, gameFolder: 'ER', autoLoad: false, open: null, state: null }]
    shell.selected = null
    shell.loading = 'mine'
    const gate = await render(Gate)
    await expect.element(gate.getByText('Loading My mod')).toBeVisible()
    shell.loading = null
    await expect.element(gate.getByText('Select a project')).toBeVisible()
    shell.open = [{ id, guid: 'mine', name: 'My mod', state: 'Loaded' }]
    shell.selected = id
    await expect.element(gate.getByText('Loading My mod')).toBeVisible()
    shell.editorStates.set(id, [])
    await expect.element(gate.getByText('Enable Param')).toBeVisible()
  } finally {
    if (previousState) shell.editorStates.set(id, previousState)
    else shell.editorStates.delete(id)
    Object.assign(shell, previous)
  }
})

test('review an entry, apply the decision to a new revision, then publish the chosen folders', async () => {
  await page.viewport(970, 825)
  let resolution: ParamResolution = { kind: 'Unresolved' }
  const paths = ['/mods/red', '/mods/blue']
  const state = (id: number): FullModState => ({
    id,
    suggestion: '/mods/Merged_Mod',
    stale: false,
    filtered: 1,
    files: [],
    summary: {
      scanned: 2,
      ignored: 0,
      copy: 0,
      identical: 0,
      conflict: 0,
      binder: 1,
      regulation: 0,
      emevd: 0,
      gparam: 0,
      esd: 0,
      conflicts: 1,
      warnings: 0,
      unresolved: resolution.kind === 'Unresolved' ? 1 : 0,
    },
    rows: [
      {
        kind: 'Entry',
        group: 2,
        index: 4,
        relative: 'item.bnd',
        earlier: '/mods/red/item.bnd',
        choice: {
          problem: {
            kind: 'BinderEntry',
            path: 'entry.bin',
            source: '/mods/blue/item.bnd',
            reason: 'Different entries',
            existing: 'One',
            incoming: 'Two',
            manual: null,
          },
          resolution,
        },
      },
    ],
  })
  const mock = mockBackend({
    'platform/pick-folder': () => paths.shift() ?? null,
    'project/full-mod/analyse': () => 14,
    'project/full-mod/state': ({ id }) => state(id),
    'project/full-mod/choose': (args) => {
      resolution = args.resolution
      return 15
    },
    'project/full-mod/build': (args) => args.folder,
    'project/full-mod/forget': () => null,
  })
  await render(Panel)
  const pick = page.getByRole('button', { name: 'Choose folder' })
  await pick.nth(0).click()
  await pick.nth(1).click()
  await page.getByRole('button', { name: 'Analyse folders' }).click()
  await expect.element(page.getByText('1 unresolved')).toBeVisible()
  await expect.element(page.getByRole('textbox', { name: 'Destination' })).toHaveValue('/mods/Merged_Mod')
  const build = page.getByRole('button', { name: 'Build', exact: true })
  await expect.element(build).toBeDisabled()
  await page.getByRole('combobox', { name: /^Resolve/ }).click()
  await page.getByText('Take later', { exact: true }).click()
  await expect.element(page.getByText('0 unresolved')).toBeVisible()
  await build.click()
  await expect.element(page.getByText('Wrote /mods/Merged_Mod')).toBeVisible()
  const sent = (name: string) => mock.calls.filter((c) => c.name === name).map((c) => c.args)
  expect(sent('project/full-mod/analyse')).toEqual([
    {
      sources: ['/mods/red', '/mods/blue'],
      options: { strategy: 'StopOnConflict', merge_entries: true, auto_upgrade: true, ignore_metadata: true },
    },
  ])
  expect(sent('project/full-mod/choose')).toEqual([
    { id: 14, scope: { kind: 'One', group: 2, index: 4 }, resolution: { kind: 'UseLater' } },
  ])
  expect(sent('project/full-mod/build')).toEqual([{ id: 15, folder: '/mods/Merged_Mod', report: true }])
  await page.getByRole('button', { name: 'Add folder' }).click()
  await expect.element(build).not.toBeInTheDocument()
  expect(sent('project/full-mod/forget')).toEqual([15])
})
