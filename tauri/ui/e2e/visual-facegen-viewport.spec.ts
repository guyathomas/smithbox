import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The ER regulation and a tiny FG head with a vertex map and shape modes.
// See crates/ed-facegen/tests/facegen_core/{editor,viewport}.rs.
const project = editorProject({
  name: 'visual-facegen-viewport',
  editor: 'facegen',
  files: '../../crates/ed-facegen/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableFaceGenEditor: true, EnableParamEditor: true },
})

test.use({ actionTimeout: 120_000 })

test('frame a face, spin it, change its body and toggle its shaping', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 2360, height: 1000 })
  await project.open(page)
  const faces = project.panel(page, 'faces')
  const scene = project.panel(page, 'viewport')
  const tools = page.locator('[data-panel^="facegen/tools"]')
  const quick = (name: string) => scene.getByRole('button', { name, exact: true })
  const checkbox = (name: string) => tools.getByRole('checkbox', { name, exact: true })
  await faces.getByRole('option').first().click()
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(scene.getByText(/^(Male|Female)$/)).toBeVisible({ timeout: 120_000 })
  await quick('Frame Face').click()
  await quick('Front').click()
  // The face data can arrive before the first uploaded model frame.
  // Sample the centre of the FLVER against a clear corner of the scene.
  await expect
    .poll(
      async () => {
        const png = await scene.locator('canvas').screenshot()
        return page.evaluate(async (base64) => {
          const bytes = Uint8Array.from(atob(base64), (s) => s.charCodeAt(0))
          const picture = await createImageBitmap(new Blob([bytes], { type: 'image/png' }))
          const buffer = document.createElement('canvas')
          buffer.width = picture.width
          buffer.height = picture.height
          const context = buffer.getContext('2d')!
          context.drawImage(picture, 0, 0)
          picture.close()
          const pixel = (x: number, y: number) => context.getImageData(buffer.width * x, buffer.height * y, 1, 1).data
          const body = pixel(0.5, 0.51)
          const clear = pixel(0.97, 0.92)
          return Math.max(...body.map((v, i) => Math.abs(v - clear[i]!)))
        }, png.toString('base64'))
      },
      { timeout: 180_000, intervals: [1000, 3000, 5000] },
    )
    .toBeGreaterThan(6)
  await project.picture(page, 'face')
  await quick('Viewport Filters').click()
  const spin = checkbox('Turntable')
  await spin.click()
  await expect(spin).toBeChecked()
  await project.picture(page, 'spinning')
  await spin.click()
  await expect(spin).not.toBeChecked()
  for (const name of ['Female', 'Male']) {
    await tools.getByRole('radio', { name, exact: true }).click()
    await expect(scene.getByText(name, { exact: true })).toBeVisible({ timeout: 120_000 })
  }
  const shape = checkbox('Apply Shape')
  const enabled = await shape.isChecked()
  await shape.click()
  await expect(shape).toBeChecked({ checked: !enabled })
  await quick('Frame Body').click()
  await project.picture(page, 'body')
  expect(problems).toEqual([])
})
