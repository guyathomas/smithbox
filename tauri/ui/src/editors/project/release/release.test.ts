import { expect, test } from 'vitest'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { LoadedRelease, ReleasePlan, ReleaseProject, ReleaseScan } from '../../../bindings/ed-project/release'
import { Release } from './release-state.svelte'

const project: ReleaseProject = { guid: 'b', name: 'Night', projectPath: '/projects/night', open: null }
const folderVersion = 'first-folder'
const review = { project, folderVersion }
const plan: ReleasePlan = {
  settings: { OutputFolder: '', ArchiveName: '', RootFolder: '', ExcludePatterns: [] },
  folder: '/projects',
  target: '/projects/Night.zip',
  prefix: '',
  exists: false,
  inside: false,
  bytes: '0',
  version: 'saved',
}
const list: ReleaseScan = {
  included: [{ relativePath: 'notes.txt', reason: 'None', size: '15', fileCount: 1, pattern: '' }],
  excluded: [],
  includedSize: '15',
  excludedSize: '0',
  excludedFileCount: 0,
  incompleteCounts: false,
  version: 'items',
}

setTexts({ PROJECT_Release_Cancelled: 'Cancelled', PROJECT_Release_Dialog_Select_Output_Folder: 'Choose' })

test('a cancelled load cannot start a scan or overwrite a newer refresh', async () => {
  let finish!: (result: LoadedRelease) => void
  const waiting = new Promise<LoadedRelease>((resolve) => (finish = resolve))
  let first = true
  const backend = mockBackend({
    'project/release/load': () => {
      if (!first) return { info: { Ready: plan }, folderVersion }
      first = false
      return waiting
    },
    'project/release/scan': () => list,
    // The worker already sent its result when the cancellation arrived.
    'task/cancel': () => null,
  })
  const release = new Release(project)
  const earlier = release.refresh()
  await expect.poll(() => first).toBe(false)
  await release.cancel()
  expect(release.scanning).toBe(false)
  expect(release.locked).toBe(false)
  await release.refresh()
  finish({ info: { Ready: { ...plan, version: 'old' } }, folderVersion: 'old-folder' })
  await earlier
  expect(release.plan?.version).toBe('saved')
  expect(release.list).toEqual(list)
  expect(backend.calls.filter(({ name }) => name === 'project/release/scan')).toHaveLength(1)
})

test('all release commands use the reviewed project even without a loaded editor', async () => {
  const backend = mockBackend({
    'project/release/load': () => ({ info: { Ready: plan }, folderVersion }),
    'project/release/scan': () => list,
    'project/release/configure': ({ change }) => ({ ...plan, settings: change.after, version: 'configured' }),
    'project/release/create': () => ({ ...plan, bytes: '1024', exists: true }),
  })
  const release = new Release(project)
  await release.refresh()
  await release.change({ RootFolder: 'Notes' })
  await release.create()
  expect(release.error).toBeUndefined()
  expect(release.created).toBe(plan.folder)
  const calls = backend.calls.filter(({ name }) => name.startsWith('project/release/'))
  expect(calls.map(({ project }) => project)).toEqual([null, null, null, null])
  expect(calls.map(({ args }) => args)).toEqual([
    project,
    review,
    { review, change: { before: plan.settings, after: { ...plan.settings, RootFolder: 'Notes' } } },
    { review, request: { planVersion: 'configured', scanVersion: 'items', allowInside: false, overwrite: false } },
  ])
})

test('a folder choice survives a blur save but never replaces a later edit', async () => {
  let choose!: (path: string) => void
  const backend = mockBackend({
    'project/release/load': () => ({ info: { Ready: plan }, folderVersion }),
    'project/release/scan': () => list,
    'project/release/configure': ({ change }) => ({ ...plan, settings: { ...change.after } }),
    'platform/pick-folder': () => new Promise<string>((resolve) => (choose = resolve)),
  })
  const release = new Release(project)
  await release.refresh()
  const saving = release.change({ ArchiveName: 'new' })
  const browsing = release.browse()
  await saving
  choose('/selected')
  await browsing
  expect(release.settings).toMatchObject({ OutputFolder: '/selected', ArchiveName: 'new' })
  const older = release.browse()
  await release.change({ OutputFolder: '/typed' })
  choose('/stale')
  await older
  expect(release.settings?.OutputFolder).toBe('/typed')
  expect(backend.calls.filter(({ name }) => name === 'project/release/configure')).toHaveLength(3)
})
