import { mkdirSync, writeFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-creation',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('create from a template, add a grid and choose a blank class', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1800, height: 1180 })
  mkdirSync(project.path('chr'), { recursive: true })
  writeFileSync(project.path('chr/c9987.chrbnd.dcx'), '')
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  const tools = page.locator('[data-panel^="map/tools"]')
  const scene = project.panel(page, 'viewport')
  const tool = async (name: string) => {
    const picker = tools.getByRole('combobox', { name: 'The tool to show' })
    if (await picker.count()) await picker.click()
    await page.getByText(name, { exact: true }).last().click()
  }
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const updated = expect.configure({ timeout: 30_000 })

  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Enemy/).dblclick()
  await tree(/^\s*c1000_9000/).click()
  await tool('Create')
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  await tab('Create at Point').click()
  const copy = button('Copy from Selection')
  await expect(copy).toBeEnabled()
  await copy.click()
  const x = tools.getByRole('textbox', { name: 'World X', exact: true })
  await x.fill('5')
  await x.press('Enter')
  await expect(x).toHaveValue('5')
  await button('Create at Point').click()
  await updated(tools.getByRole('status')).toContainText(/Created c1000_\d+ in m10_00_00_00/)
  await updated(tree(/c1000_9001/)).toBeVisible()
  await project.picture(page, '1-template')
  await page.keyboard.press('Control+z')
  await updated(tree(/c1000_9001/)).toHaveCount(0)
  await tab('Mass Create').click()
  await tools.getByRole('searchbox').fill('c9987')
  await updated(button('Create 1 Part')).toBeEnabled()
  await button('Create 1 Part').click()
  await updated(tools.getByRole('status')).toContainText('Created 1 part in m10_00_00_00')
  await updated(tree(/c9987_9000/)).toBeVisible()
  await project.picture(page, '2-grid')
  await page.keyboard.press('Control+z')
  await updated(tree(/c9987_9000/)).toHaveCount(0)
  await tab('Create').click()
  await tools.getByRole('combobox', { name: 'Object type' }).click()
  await page.getByRole('option', { name: 'Region', exact: true }).click()
  await tools.getByRole('button', { name: /^Create / }).click()
  await updated(tools.getByRole('status')).toContainText(/Created .* in m10_00_00_00/)
  await page.keyboard.press('Control+z')
  expect(errors).toEqual([])
})
