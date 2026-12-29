import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-edge',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_edge',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('draw a Sekiro object ledge, move its shared vertex and save a grapple', async ({ page }) => {
  test.setTimeout(450_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1840, height: 1260 })
  await project.open(page)
  await project.panel(page, 'files').getByRole('tab', { name: 'Objects', exact: true }).click()
  const row = project.row(page, 'files', 'o000100')
  await row.click()
  await expect(project.panel(page, 'viewport').locator('canvas')).toBeVisible({ timeout: 120_000 })
  const tools = page.locator('[data-panel^="model/tools"]')
  const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Edges', exact: true }).click()
  } else await button('Edges').click()
  const draw = button('Draw Ledge (Hang)')
  await expect(draw).toBeEnabled({ timeout: 60_000 })
  await draw.click()
  const place = button('Place point')
  const x = tools.getByRole('textbox', { name: 'Local coordinates X', exact: true })
  await place.click()
  const finish = button('Finish Chain')
  await expect(finish).toBeVisible()
  await x.fill('4')
  await x.press('Enter')
  await place.click()
  await expect(tools).toContainText('1 entries')
  await finish.click()
  await button('Split Segment').click()
  await expect(tools).toContainText('2 entries')
  await button('Select and Move').click()
  await button('Pick End').click()
  const y = tools.getByRole('textbox', { name: 'Move shared point Y', exact: true })
  await y.fill('3')
  await y.press('Enter')
  await expect(tools.getByRole('textbox', { name: 'End Y', exact: true })).toHaveValue('3')
  await button('Frame entry').click()
  await project.picture(page, '1-chain')
  await button('Add Grapple Point').click()
  await place.click()
  await expect(tools).toContainText('3 entries')
  await button('Duplicate Entry').click()
  await expect(tools).toContainText('4 entries')
  await button('Fix All').click()
  await expect(tools).toContainText('3 entries')
  await button('Stop Editing in Viewport').click()
  await project.picture(page, '2-grapple')
  await page.keyboard.press('Control+s')
  await expect.poll(() => existsSync(project.path('obj/o000100.objbnd.dcx')), { timeout: 60_000 }).toBe(true)
  await expect(row).not.toContainText('*')
  expect(errors).toEqual([])
})
