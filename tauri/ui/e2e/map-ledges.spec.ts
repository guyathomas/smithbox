import { cpSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-ledges',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/ledges',
  game: 7,
  enables: { EnableMapEditor: true },
})

test('draw, split and repair a Sekiro ledge and switch to wall painting', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  mkdirSync(project.path('map/mapstudio'), { recursive: true })
  cpSync(
    join(import.meta.dirname, '../../crates/ed-maptools/tests/fixtures/ledges/collision.msb.dcx'),
    project.path('map/mapstudio/m10_00_00_00.msb.dcx'),
    { recursive: true },
  )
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

  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Collision/).dblclick()
  await tree(/^\s*h000123/).click()
  await tool('Edges')
  await button('Create EDGE File').click()
  await expect(tools).toContainText('0 entries')
  await button('Draw Ledge (Hang)').click()
  const x = tools.getByRole('textbox', { name: 'Local coordinates X', exact: true })
  await button('Place point').click()
  await expect(button('Finish Chain')).toBeVisible()
  await x.fill('4')
  await x.press('Enter')
  await button('Place point').click()
  await expect(tools).toContainText('1 entries')
  await button('Finish Chain').click()
  await button('Split Segment').click()
  await expect(tools).toContainText('2 entries')
  await expect(tools.getByRole('textbox', { name: 'End X', exact: true })).toHaveValue('2')
  await button('Pick End').click()
  const y = tools.getByRole('textbox', { name: 'Move shared point Y', exact: true })
  await y.fill('3')
  await y.press('Enter')
  await expect(tools.getByRole('textbox', { name: 'End Y', exact: true })).toHaveValue('3')
  await button('Duplicate Entry').click()
  await expect(tools).toContainText('3 entries')
  await expect(button('Fix All')).toBeVisible()
  await project.picture(page, '1-chain')
  await button('Fix All').click()
  await expect(tools).toContainText('2 entries')
  await page.keyboard.press('Control+z')
  await expect(tools).toContainText('3 entries')
  await tool('Walls')
  await button('Block jumping').click()
  await expect(button('Block jumping')).toHaveAttribute('aria-pressed', 'true')
  await button('Stop painting').click()
  await expect(button('Stop painting')).toHaveAttribute('aria-pressed', 'true')
  await project.picture(page, '2-walls')
  expect(errors).toEqual([])
})
