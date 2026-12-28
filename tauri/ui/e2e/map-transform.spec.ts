import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-transform',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('translate with keys and steps, rotate, replicate and undo', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1800, height: 1180 })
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
  await tool('Transform')
  const field = (name: string) => project.panel(page, 'properties').getByRole('textbox', { name, exact: true })
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const x = field('Position X')
  await updated(x).toHaveValue('0')
  await tools.getByRole('combobox', { name: /Current increment/ }).click()
  await page.getByRole('option', { name: '5 · 1', exact: true }).click()
  await button('Move +X').click()
  await updated(x).toHaveValue('1')
  await page.keyboard.press('Control+ArrowRight')
  await updated(x).toHaveValue('2')
  await project.picture(page, '1-translate')
  await tab('Rotate').click()
  await button('Rotate +X').click()
  await updated(field('Rotation X')).toHaveValue(/^90(?:\.0+)?$/)
  await page.keyboard.press('Control+z')
  await updated(field('Rotation X')).toHaveValue('0')
  await tab('Reset Transform').click()
  await button('Reset position').click()
  await updated(x).toHaveValue('0')
  await page.keyboard.press('Control+z')
  await updated(x).toHaveValue('2')

  await tool('Duplicate')
  await tab('Replicate').click()
  await tools.getByRole('combobox', { name: /Pattern/ }).click()
  await page.getByRole('option', { name: 'Line', exact: true }).click()
  await updated(tools.getByRole('textbox', { name: 'Spacing' })).toHaveValue('25')
  await button('Replicate').click()
  await updated(tree(/c1000_9001/)).toBeVisible()
  await updated(x).toHaveValue('27')
  await project.picture(page, '2-replicate')
  await page.keyboard.press('Control+z')
  await updated(tree(/c1000_9001/)).toHaveCount(0)
  await updated(x).toHaveValue('2')
  expect(errors).toEqual([])
})
