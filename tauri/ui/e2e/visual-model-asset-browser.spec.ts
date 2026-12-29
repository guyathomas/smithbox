import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-asset-browser',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_asset',
  game: 8,
  enables: { EnableModelEditor: true },
})

test('open a filtered asset from Model Browser and follow it into Contents', async ({ page }) => {
  test.setTimeout(180_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1840, height: 1260 })
  await project.open(page)
  const tools = page.locator('[data-panel^="model/tools"]')
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  const nav = tools.getByRole('button', { name: 'Model Browser', exact: true })
  await expect(picker.or(nav).first()).toBeVisible()
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Preview: Model Browser', exact: true }).click()
  } else await nav.click()

  await expect(tools.getByText('Double-click an asset to load it.')).toBeVisible()
  const browser = tools.locator('.browser')
  const search = browser.getByRole('textbox', { name: 'Search...', exact: true })
  const asset = browser.getByRole('button', { name: /aeg001_003/i })
  await expect(asset).toBeVisible()
  await search.fill('AEG001_004')
  await expect(browser.getByText('No matching models.')).toBeVisible()
  await expect(asset).toHaveCount(0)
  await search.fill('AEG001_003')
  await asset.click()
  await expect(asset).toHaveAttribute('aria-pressed', 'true')
  const files = project.panel(page, 'files')
  const tab = files.getByRole('tab', { name: 'Assets', exact: true })
  await expect(tab).toHaveAttribute('aria-selected', 'false')
  await asset.dblclick()
  await expect(tab).toHaveAttribute('aria-selected', 'true')
  await expect(project.row(page, 'files', 'aeg001_003')).toHaveAttribute('aria-selected', 'true')
  const contents = project.panel(page, 'contents')
  await expect(contents.getByRole('treeitem', { name: /^aeg001_003/i })).toBeVisible({ timeout: 60_000 })
  await expect(contents.getByRole('treeitem', { name: /^Mesh \(/ })).toBeVisible()
  const scene = project.panel(page, 'viewport')
  const canvas = scene.locator('canvas')
  await expect(canvas).toBeVisible({ timeout: 90_000 })
  await expect(scene).toContainText('2 meshes, 2 triangles', { timeout: 60_000 })
  // The render counters can update before the WebView displays the frame.
  // Sample the middle of the canvas, clear of the header and the timing overlay.
  await expect
    .poll(
      async () => {
        const shot = await canvas.screenshot()
        return page.evaluate(async (data) => {
          const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
          const picture = await createImageBitmap(new Blob([bytes], { type: 'image/png' }))
          const buffer = document.createElement('canvas')
          buffer.width = 128
          buffer.height = 256
          const context = buffer.getContext('2d')!
          context.drawImage(picture, 0, 0, 128, 256)
          picture.close()
          const clear = context.getImageData(124, 16, 1, 1).data
          const area = context.getImageData(8, 32, 112, 192).data
          return area.filter((value, i) => Math.abs(value - clear[i % 4]!) > 10).length
        }, shot.toString('base64'))
      },
      { timeout: 90_000, intervals: [1000, 3000] },
    )
    .toBeGreaterThan(50)
  await project.picture(page, 'loaded')
  expect(errors).toEqual([])
})
