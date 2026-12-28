import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Reuse the C# simulator fixture, including its attack and spell links.
const project = editorProject({
  name: 'visual-projectile-ui',
  editor: 'projectile',
  files: '../../crates/ed-projectile/tests/fixtures/projectile_sim',
  game: 8,
  enables: { EnableParamEditor: true, EnableProjectileEditor: true },
})

test.beforeAll(() => {
  const folder = project.folder()
  const fixture = JSON.parse(readFileSync(join(folder, 'editor.json'), 'utf8')) as { Regulation: string }
  const data = Buffer.from(fixture.Regulation, 'base64')
  for (const to of ['game', 'project']) writeFileSync(join(folder, to, 'regulation.bin'), data)
})
test.use({ actionTimeout: 120_000 })

test('frame and replay a projectile, inspect its attack and toggle the bullets of a spell', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (e) => problems.push(e.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const list = project.panel(page, 'rows')
  const scene = project.panel(page, 'viewport')
  const fields = project.panel(page, 'properties')
  const tools = page.locator('[data-panel^="projectile/tools"]')
  const quick = (name: string) => scene.getByRole('button', { name, exact: true })
  await list.getByRole('option', { name: '100 Dart', exact: true }).click()
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await project.picture(page, '0-playback')
  await expect(fields.getByText('100 Dart', { exact: true })).toBeVisible({ timeout: 60_000 })
  await fields.getByRole('button', { name: 'Open in Param Editor' }).click()
  const bullets = page.locator('[data-panel="param/rows@0"]').getByRole('listbox', { name: 'Rows' })
  // The row count arrives before the virtual list has fetched the first page.
  await expect(bullets.getByRole('option', { name: '100 Dart', exact: true })).toHaveAttribute(
    'aria-selected',
    'true',
    {
      timeout: 60_000,
    },
  )
  await expect(bullets.getByRole('option', { name: /Dart again/ })).toHaveAttribute('aria-selected', 'false')
  await bullets.getByRole('option', { name: '200 Heavy', exact: true }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Jump', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Open in Projectile Editor', exact: true }).click()
  await expect(fields.getByText('200 Heavy', { exact: true })).toBeVisible({ timeout: 60_000 })
  await list.getByRole('option', { name: '100 Dart', exact: true }).click()
  await quick('Stop').click()
  await quick('Frame').click()
  await quick('Playback').click()
  await expect(tools.getByText('100 Dart', { exact: true })).toBeVisible()
  await tools.getByRole('button', { name: '1.00s 101' }).first().click()
  await fields.getByRole('tab', { name: 'AtkParam_Pc' }).click()
  await expect(fields.getByText('used by the simulation')).toBeVisible()
  await project.picture(page, '1-attack')
  await list.getByRole('combobox').click()
  await page.getByRole('option', { name: 'Magic (spells)', exact: true }).click()
  await project.row(page, 'rows', 'Both casts').click()
  const charged = tools.getByRole('checkbox', { name: /200 Heavy/ })
  await expect(charged).toBeVisible()
  const enabled = await charged.isChecked()
  await charged.click()
  await expect(charged).toBeChecked({ checked: !enabled })
  await quick('Stop').click()
  await quick('Play').click()
  await project.picture(page, '2-spell')
  expect(problems).toEqual([])
})
