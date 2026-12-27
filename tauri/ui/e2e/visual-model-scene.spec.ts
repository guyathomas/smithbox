import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The model of a project in 3D. The files are made by crates/ed-model/tests/ui_lists.rs. What a picture shows is tested
// from Rust (crates/ed-model/src/scene/tests.rs)
const project = editorProject({
  name: 'visual-model-scene',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('a model in its viewport', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const viewport = project.panel(page, 'viewport')
  const button = (name: string) => viewport.getByRole('button', { name, exact: true })
  await expect(button('Mesh')).toBeVisible({ timeout: 120_000 })

  await project.panel(page, 'files').getByRole('textbox').fill('c10')
  await project.row(page, 'files', 'c1000').click()
  await project.row(page, 'models', 'c1000_1').click()
  const contents = project.panel(page, 'contents')
  const entry = (name: string | RegExp) => contents.getByRole('treeitem', { name })
  await entry(/^Node \(7\)/).click()
  await page.keyboard.press('ArrowRight')

  // The names of the bones over the picture
  await button('Settings').click()
  await page.getByRole('menuitem', { name: 'Filters', exact: true }).click()
  const names = page.getByRole('menuitemcheckbox', { name: 'Bone Names', exact: true })
  const onSelection = page.getByRole('menuitemcheckbox', { name: 'Labels on Selection Only', exact: true })
  for (const [box, wanted] of [
    [names, 'true'],
    [onSelection, 'false'],
  ] as const) {
    if ((await box.getAttribute('aria-checked')) !== wanted) await box.click()
    await expect(box).toHaveAttribute('aria-checked', wanted)
  }
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await entry(/^Pelvis/).click()
  const label = viewport.getByText('Pelvis', { exact: true })
  await expect(label).toBeVisible({ timeout: 60_000 })
  // Framed, it is in the middle
  const middle = async () => {
    const [at, box] = [await label.boundingBox(), await viewport.locator('canvas').first().boundingBox()]
    return at && box ? Math.hypot(at.x - box.x - box.width / 2, at.y - box.y - box.height / 2) : Infinity
  }
  await page.keyboard.press('f')
  await expect.poll(middle).toBeLessThan(80)
  await project.picture(page, '1-bones')

  await button('Bone').click()
  await expect(label).toBeHidden()
  await button('Mesh').click()
  await expect(button('Mesh')).toHaveAttribute('aria-pressed', 'false')
  expect(problems).toEqual([])
})
