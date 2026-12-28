import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-scene',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('view a live model, label the bones, rotate and frame it', async ({ page }) => {
  test.setTimeout(300_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const scene = project.panel(page, 'viewport')
  const menu = async (name: string) => {
    await scene.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('menuitem', { name, exact: true }).hover()
  }
  await project.row(page, 'files', 'c1000').click()
  const file = project.row(page, 'models', 'c1000_1')
  await file.click()
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(scene).toContainText('2 meshes', { timeout: 60_000 })
  await menu('Filters')
  await page.getByRole('menuitemcheckbox', { name: 'Bone Names' }).click()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(scene.getByText('Hand', { exact: true })).toBeVisible({ timeout: 60_000 })
  const contents = project.panel(page, 'contents')
  const entry = (name: RegExp) => contents.getByRole('treeitem', { name })
  await entry(/^Node \(7\)/).click()
  const pelvis = entry(/^Pelvis/)
  await pelvis.click()
  await expect(pelvis).toHaveAttribute('aria-selected', 'true')
  const label = scene.getByText('Pelvis', { exact: true })
  await expect(label).toBeVisible()
  const distanceFromCenter = async () => {
    const at = await label.boundingBox()
    const box = await scene.locator('canvas').first().boundingBox()
    return at && box ? Math.hypot(at.x + at.width / 2 - box.x - box.width / 2, at.y - box.y - box.height / 2) : Infinity
  }
  await page.keyboard.press('f')
  await expect.poll(distanceFromCenter, { timeout: 15_000 }).toBeLessThan(80)
  await project.picture(page, '1-bones')
  const bone = scene.getByRole('button', { name: 'Bone', exact: true })
  await bone.click()
  await expect(label).toBeHidden()
  await bone.click()
  await expect(label).toBeVisible()
  await menu('Display Carousel')
  await page.getByRole('menuitem', { name: /Rotate 90° about Y/ }).click()
  await scene.getByRole('button', { name: 'Frame all', exact: true }).click()
  await menu('Display Carousel')
  await page.getByRole('menuitem', { name: 'Display Rotation', exact: true }).click()
  const spin = page.getByRole('checkbox', { name: 'Spin', exact: true })
  await expect(spin).toBeVisible()
  await spin.click()
  await expect(spin).toBeChecked()
  await project.picture(page, '2-turntable')
  await page.getByRole('button', { name: 'Reset', exact: true }).click()
  await expect(spin).not.toBeChecked()
  await expect(file).not.toContainText('*')
  await menu('Filters')
  await page.getByRole('menuitemcheckbox', { name: 'Mesh', exact: true }).click()
  const mesh = scene.getByRole('button', { name: 'Mesh', exact: true })
  await expect(mesh).toHaveAttribute('aria-pressed', 'false')
  await expect(scene).not.toContainText('2 meshes')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await project.picture(page, '3-hidden')
  await mesh.click()
  await expect(mesh).toHaveAttribute('aria-pressed', 'true')
  await expect(scene).toContainText('2 meshes')
  expect(problems).toEqual([])
})
