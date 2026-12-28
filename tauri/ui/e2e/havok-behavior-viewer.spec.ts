import { copyFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The generated behavior references animations not found in this small test
// package. The shared catalog still provides independent, playable clips.
const project = editorProject({
  name: 'havok-behavior-viewer',
  editor: 'behavior',
  files: '../../crates/ed-havok/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
})
test.use({ actionTimeout: 120_000 })

test('the selected graph and manual character share the animation viewport', async ({ page }) => {
  test.setTimeout(600_000)
  const crates = join(import.meta.dirname, '../../crates')
  copyFileSync(
    join(crates, 'ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx'),
    join(project.folder(), 'project/chr/c2010.chrbnd.dcx'),
  )
  for (const file of ['c2000.anibnd.dcx', 'c2000_div00.anibnd.dcx']) {
    copyFileSync(
      join(crates, 'sb-resources/tests/fixtures/animation_data/anibnds/er/chr', file),
      join(project.folder(), 'game/chr', file),
    )
  }
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 2160, height: 1180 })
  await project.open(page)
  const view = page.locator('[data-panel="behavior/viewport"]')
  const clips = page.locator('[data-panel="behavior/animation"]')
  const quick = (name: string) => clips.getByRole('button', { name, exact: true })
  const tools = page.locator('[data-panel^="behavior/tools"]')
  const contents = project.panel(page, 'contents')
  await project.row(page, 'files', 'c9997').click()
  await expect(view.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(quick('Frame')).toBeEnabled({ timeout: 120_000 })
  await quick('Frame').click()
  await expect(clips.getByText(/^Character: c2010/)).toBeVisible()
  await project.panel(page, 'categories').locator('input[value=Clips]').check()
  await contents.getByRole('option', { name: /a000_002001/ }).click()
  await expect(clips.getByText(/c2010 has no animation file for/)).toBeVisible({ timeout: 60_000 })
  await expect(clips.getByRole('button', { name: /002001/ })).toHaveAttribute('aria-pressed', 'true')
  await project.picture(page, 'selection')

  const available = clips.getByRole('button', { name: /a000_003000/ })
  await available.click()
  await expect(available).toHaveAttribute('aria-pressed', 'true', { timeout: 60_000 })
  await project.picture(page, 'clip')
  await quick('Unload').click()
  await expect(clips.getByText(/^No character is loaded/)).toBeVisible({ timeout: 60_000 })
  await expect(quick('Frame')).toBeDisabled()
  await quick('Character Selector').click()
  await tools.getByPlaceholder('Filter...').fill('2010')
  await tools.getByRole('button', { name: /^c2010/ }).click()
  await expect(quick('Frame')).toBeEnabled({ timeout: 120_000 })
  await project.picture(page, 'manual')
  expect(errors).toEqual([])
})
