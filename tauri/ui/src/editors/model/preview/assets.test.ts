import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { newSettings, texts } from '$lib/settings/testing'
import { tools } from '$lib/shell/define'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import './panels'

const name = 'AEG001_001'
const character = { id: 1, name, path: '/chr/aeg001_001.chrbnd.dcx', list: 'characters' as const }
const asset = { id: 3, name, path: '/asset/aeg001_001.geombnd.dcx', list: 'assets' as const }
const alias = { id: 2, cells: ['AEG001_002', name] }
let nextProject = 2920

async function setup(preview = false) {
  await page.viewport(900, 750)
  setTexts(texts)
  const settings = newSettings()
  settings.Interface_Asset_Browser_Use_Previews = preview
  const project = ++nextProject
  const lists = fakeLists({
    characters: [{ id: character.id, cells: [character.name] }],
    assets: [alias, { id: asset.id, cells: [asset.name.toLowerCase()] }],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'list/open': (open, context) => {
      const { list } = open.args as { list: string }
      return lists.handlers['list/open']!({ ...open, source: list }, context)
    },
    'settings/get': () => settings,
    'model/view/file': ({ view }) => ({
      file: view === 2 ? character : asset,
      models: [name],
      asked: null,
      error: null,
      hasAssets: true,
    }),
    'preview/browser/models': () => [{ id: name, modelName: name, alias: 'Gate', tags: [], assetMapId: null }],
    'viewport/model-thumbnail': () => new ArrayBuffer(0),
    'model/view/choose': () => null,
  })
  const { default: of } = await tools.get('model/asset-browser')!.load()
  const mounted = await render(Panel, { of, project, view: 2 })
  const entry = page.getByRole('button', { name: /AEG001_001/ })
  await expect.element(entry).toBeVisible()
  const calls = (name: string) => mock.calls.filter((call) => call.name === name)
  return { entry, calls, mock, lists, project, mounted }
}

test('the Model Browser in Preview opens an asset in its own view, ignoring a matching character and alias', async () => {
  expect(tools.get('model/asset-browser')).toMatchObject({
    title: 'MODEL_AssetBrowser_Header',
    category: 'EDITOR_ToolCategory_Preview',
  })
  expect(tools.get('model/variant')?.category).toBe('EDITOR_ToolCategory_Authoring')
  const { entry, calls, project } = await setup()
  await expect.element(page.getByText(texts.MODEL_AssetBrowser_Hint!)).toBeVisible()
  expect(calls('preview/browser/models').at(-1)).toMatchObject({ project, args: { kind: 'Asset', map: null } })
  await expect.element(entry).toHaveAttribute('aria-pressed', 'false')
  await entry.click()
  await expect.element(entry).toHaveAttribute('aria-pressed', 'true')
  expect(calls('list/open')).toHaveLength(0)
  await entry.dblClick()
  await vi.waitFor(() =>
    expect(calls('model/view/choose')).toMatchObject([
      { project, args: { view: 2, file: asset.id, load: { kind: 'first' } } },
    ]),
  )
  expect(calls('list/open')).toMatchObject([
    { project, args: { source: 'model/files', args: { view: 2, list: 'assets', name } } },
  ])
  expect(calls('list/close')).toHaveLength(1)
})

test('Enter in thumbnail mode reports a missing asset without loading the alias hit', async () => {
  const { entry, calls, lists } = await setup(true)
  lists.rows.assets = [alias]
  await vi.waitFor(() =>
    expect(calls('viewport/model-thumbnail')).toMatchObject([{ args: { id: name, kind: 'Asset', mapId: null } }]),
  )
  await entry.click()
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByRole('alert')).toMatchTextContent(name)
  expect(calls('model/view/choose')).toHaveLength(0)
  expect(calls('list/close')).toHaveLength(1)
})

async function pendingLookup() {
  const browser = await setup()
  const { entry, calls, lists, mock } = browser
  let release!: () => void
  const wait = new Promise<void>((resolve) => {
    release = resolve
  })
  mock.use({
    'list/window': async (args, context) => {
      await wait
      return lists.handlers['list/window']!(args, context)
    },
  })
  await entry.dblClick()
  await vi.waitFor(() => expect(calls('list/window')).toHaveLength(1))
  return { ...browser, release }
}

test('a shared browser follows the new view without applying the old view’s pending lookup', async () => {
  const { entry, calls, mounted, project, release } = await pendingLookup()
  await mounted.rerender({ view: 3 })
  await vi.waitFor(() => expect(calls('model/view/file').at(-1)?.args).toEqual({ view: 3 }))
  await expect.element(entry).toHaveAttribute('aria-pressed', 'true')
  release()
  await vi.waitFor(() => expect(sharedOf(project).choosing(2).round).toBe(1))
  expect(calls('model/view/choose')).toHaveLength(0)
  await entry.dblClick()
  await vi.waitFor(() =>
    expect(calls('model/view/choose')).toMatchObject([
      { project, args: { view: 3, file: asset.id, load: { kind: 'first' } } },
    ]),
  )
  expect(calls('list/close')).toHaveLength(2)
})

test('cancelling the view’s shared loading job also cancels a slow browser lookup', async () => {
  const { calls, project, release } = await pendingLookup()
  const choosing = sharedOf(project).choosing(2)
  expect(choosing.running).toBe(true)
  choosing.cancel()
  release()
  await vi.waitFor(() => expect(choosing.running).toBe(false))
  expect(calls('model/view/choose')).toHaveLength(0)
  expect(calls('list/close')).toHaveLength(1)
})
