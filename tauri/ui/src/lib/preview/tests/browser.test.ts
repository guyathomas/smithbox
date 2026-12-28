import { afterEach, expect, it, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import Browsers from './Browsers.svelte'

function setup(ids: string[]) {
  const settings = newSettings()
  settings.Interface_Asset_Browser_Use_Previews = true
  setTexts(texts)
  return mockBackend({
    'settings/get': () => settings,
    'preview/browser/models': () => ids.map((id) => ({ id, modelName: id, tags: [], alias: '', assetMapId: null })),
  })
}

afterEach(() => vi.restoreAllMocks())

const images = () => Array.from(document.querySelectorAll<HTMLImageElement>('button[data-cell] img'), (img) => img.src)
const png = () => {
  const pixel = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
  return Uint8Array.from(atob(pixel), (letter) => letter.charCodeAt(0)).buffer
}

it('refreshes every open browser in the project, including unavailable entries, and releases old URLs', async () => {
  const mock = setup(['aeg001_001'])
  const freed = vi.spyOn(URL, 'revokeObjectURL')
  const loaded: number[] = []
  mock.use({
    'viewport/model-thumbnail': (_, { project }) => {
      loaded.push(project!)
      if (project === 1 && loaded.filter((id) => id === 1).length === 2)
        throw new ApiError({ code: 'NotFound', message: 'Model missing', details: null })
      return png()
    },
    'viewport/clear-thumbnails': (_, { project }) => {
      mock.emit({ kind: 'previews-changed', project: project! })
      return null
    },
  })
  const { unmount } = await render(Browsers, { projects: [1, 1, 2] })
  await expect.poll(images).toHaveLength(2)
  await expect.element(page.getByText(texts.EDITOR_ModelPreview_Unavailable!)).toBeVisible()
  const [old, other] = images()
  await page.getByRole('button', { name: texts.EDITOR_ModelPreview_Refresh!, exact: true }).first().click()
  await expect.poll(images).toHaveLength(3)
  expect(loaded.filter((id) => id === 1)).toHaveLength(4)
  expect(loaded.filter((id) => id === 2)).toHaveLength(1)
  expect(freed).toHaveBeenCalledWith(old)
  expect(images()).not.toContain(old)
  expect(images()).toContain(other)
  expect(freed).not.toHaveBeenCalledWith(other)
  const retained = images()
  await unmount()
  for (const url of [old, ...retained]) expect(freed.mock.calls.filter(([item]) => url === item)).toHaveLength(1)
})

it('explains damaged models and retries the stopped renderer without discarding valid previews', async () => {
  const mock = setup(['aeg001_001', 'aeg001_002', 'aeg001_003', 'aeg001_004'])
  const loaded: string[] = []
  let broken = true
  mock.use({
    'viewport/model-thumbnail': ({ id }) => {
      loaded.push(id)
      if (id === 'aeg001_001') throw new ApiError({ code: 'Invalid', message: 'No mesh in file', details: null })
      if (broken && id === 'aeg001_003')
        throw new ApiError({ code: 'Unsupported', message: 'Graphics unavailable', details: null })
      return png()
    },
  })
  await render(Browsers)
  await expect.element(page.getByRole('alert')).toMatchTextContent('Graphics unavailable')
  expect(loaded).toEqual(['aeg001_001', 'aeg001_002', 'aeg001_003'])
  const [ready] = images()
  expect(ready).toBeDefined()
  await page.getByRole('button', { name: /aeg001_001/ }).hover()
  await expect.element(page.getByRole('tooltip')).toMatchTextContent('No mesh in file')
  broken = false
  await page.getByRole('button', { name: texts.EDITOR_Fault_Retry!, exact: true }).click()
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
  await expect.poll(images).toHaveLength(3)
  expect(images()[0]).toBe(ready)
  expect(loaded).toEqual(['aeg001_001', 'aeg001_002', 'aeg001_003', 'aeg001_003', 'aeg001_004'])
})
