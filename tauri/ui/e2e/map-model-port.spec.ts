import { existsSync } from 'node:fs'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 30_000 })
const project = editorProject({
  name: 'map-model-port',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/asset_transfer_project',
  game: 5,
  enables: { EnableMapEditor: true, EnableTextureViewer: true },
})

test('the Model Browser ports a foreign piece and undoes the switch without removing its file', async ({ page }) => {
  test.setTimeout(240_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1780, height: 1280 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tools = page.locator('[data-panel^="map/tools"]')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  const target = 'm30_00_00_00'
  await maps.getByRole('textbox').fill(target)
  await maps.getByRole('option', { name: new RegExp(target) }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m30_00_00_00/)).toBeVisible()
  await tree(/^Part$/).dblclick()
  await tree(/^\s*Map ?Piece/).dblclick()
  await tree(/^\s*m000500_0000/).click()

  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Model Browser', exact: true }).click()
  } else {
    await tools.getByRole('button', { name: 'Model Browser', exact: true }).click()
  }
  await tools.getByRole('combobox', { name: /^Map: m30_00_00_00\b/ }).click()
  await page
    .locator('.kit-popup')
    .getByRole('option', { name: /m31_00_00_00/ })
    .click()
  await tools.getByRole('button', { name: /^m000500\b/ }).dblclick()
  const dialog = page.getByRole('dialog', { name: 'Port Map Piece' })
  const number = dialog.getByRole('textbox', { name: 'New ID' })
  // The bundled DS3 dictionary also reserves pieces 502 through 511 in the destination.
  await expect(number).toHaveValue('000512')
  await number.fill('000501')
  await number.press('Tab')
  await expect(dialog.getByText(/already exists in the target map/)).toBeVisible()
  await number.fill('000777')
  await number.press('Tab')
  await expect(dialog.getByText(/model name m000777/)).toBeVisible()
  const file = project.path('map/m30_00_00_00/m30_00_00_00_000777.mapbnd.dcx')
  expect(existsSync(file)).toBe(false)
  await project.picture(page, '1-review')
  await dialog.getByRole('button', { name: 'Port', exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await expect(tools.getByRole('status')).toContainText('Ported m31_00_00_00_000500 as m30_00_00_00_000777')
  await expect(tree(/^\s*m000777_/)).toBeVisible()
  await expect(tree(/^\s*m000501_0000/)).toBeVisible()
  expect(existsSync(file)).toBe(true)
  await page.keyboard.press('ControlOrMeta+z')
  await expect(tree(/^\s*m000500_0000/)).toBeVisible()
  await expect(tree(/^\s*m000777_/)).toHaveCount(0)
  expect(existsSync(file)).toBe(true)
  expect(errors).toEqual([])
})
