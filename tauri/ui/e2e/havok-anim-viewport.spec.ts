import { copyFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// HavokAnimSession supplies the clips and the Model Editor's generated binder
// supplies a small skinned model, as in ed-animation/tests/viewport.rs.
const project = editorProject({
  name: 'havok-anim-viewport',
  editor: 'animation',
  files: '../../crates/ed-animation/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableAnimationEditor: true },
})
test.use({ actionTimeout: 120_000 })

test('the clip and the lead-in play in the 3D view and timeline together', async ({ page }) => {
  test.setTimeout(600_000)
  copyFileSync(
    join(import.meta.dirname, '../../crates/ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx'),
    join(project.folder(), 'project/chr/c2050.chrbnd.dcx'),
  )
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 2460, height: 1200 })
  await project.open(page)
  const models = project.panel(page, 'models')
  const clips = project.panel(page, 'clips')
  const timeline = project.panel(page, 'timeline')
  const scene = project.panel(page, 'viewport')
  const quick = (name: string) => scene.getByRole('button', { name, exact: true })
  const tools = page.locator('[data-panel^="animation/tools"]')
  const tool = (name: string) => tools.getByRole('navigation').getByRole('button', { name, exact: true })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const transport = (name: string) => timeline.getByRole('button', { name, exact: true })
  await models.getByRole('textbox').fill('c2050')
  await models.getByRole('option', { name: /c2050/ }).click()
  await clips.getByRole('option', { name: 'a000_003001' }).click()
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(quick('Frame Character')).toBeEnabled({ timeout: 120_000 })
  await quick('Frame Character').click()
  await transport('Pause').click()
  await transport('Last frame').click()
  const position = timeline.getByText(/^\s*Frame \d+ \/ \d+/)
  await expect(position).toContainText('Frame 3 / 3')
  await quick('Onion Skin').click()
  await expect(quick('Onion Skin')).toHaveAttribute('aria-pressed', 'true')
  await quick('Travel').click()
  await expect(quick('Travel')).toHaveAttribute('aria-pressed', 'true')
  await project.picture(page, 'motion')

  await quick('Configuration').click()
  const skeleton = tools.getByRole('checkbox', { name: 'Show Skeleton', exact: true })
  await expect(skeleton).toBeChecked()
  await quick('Show Skeleton').click()
  await expect(skeleton).not.toBeChecked()
  await expect(quick('Show Joints')).toHaveAttribute('aria-disabled', 'true')
  await skeleton.click()
  await expect(quick('Show Skeleton')).toHaveAttribute('aria-pressed', 'true')
  const opacity = tools.getByRole('textbox', { name: 'Mesh Opacity', exact: true })
  await opacity.fill('0.55')
  await opacity.press('Enter')
  await quick('Mesh').click()
  await expect(opacity).toHaveValue('0')
  await quick('Mesh').click()
  await expect(opacity).toHaveValue('0.55')
  await project.picture(page, 'display')

  await tool('Transition').click()
  await tools.getByRole('combobox', { name: /^Lead-in($|:)/ }).click()
  await page.locator('.kit-popup').getByRole('option', { name: 'a000_000000', exact: true }).click()
  await button('Preview from a000_000000').click()
  await transport('Pause').click()
  await expect(button('Stop Preview')).toBeVisible()
  await expect(position).toContainText(/ \/ [4-7]/)
  await project.picture(page, 'transition')
  await button('Stop Preview').click()
  await expect(position).toContainText(' / 3')
  expect(errors).toEqual([])
})
