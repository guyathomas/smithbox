import { cpSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 45000 })

function ui(page: Page, project: ReturnType<typeof editorProject>) {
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
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  async function load(map: string) {
    await page.setViewportSize({ width: 1840, height: 1240 })
    await project.open(page)
    await add(map)
    await expect(scene.locator('canvas')).toBeVisible({ timeout: 120000 })
  }
  async function add(map: string) {
    await maps.getByRole('textbox').fill(map)
    await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
    await expect(tree(new RegExp('^\\s*' + map))).toBeVisible()
  }
  return { tools, tree, tool, button, tab, load, add, errors, scene }
}

const project = editorProject({
  name: 'map-browsers',
  editor: 'map',
  game: 8,
  files: '../../crates/ed-maptools/tests/fixtures/browsers/maps',
  enables: { EnableMapEditor: true },
})

test('Explore links and IDs, restore a vanilla object, and place models without stealing the selection', async ({
  page,
}) => {
  test.setTimeout(420000)
  const { tools, tool, button, tab, load, tree, errors } = ui(page, project)
  mkdirSync(project.path('chr'), { recursive: true })
  cpSync(
    join(import.meta.dirname, '../../crates/ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx'),
    project.path('chr/c1000.chrbnd.dcx'),
  )
  await load('m10_00_00_00')
  await tool('Model Browser')
  const choice = tools.getByRole('button', { name: /^c1000\b/ })
  await expect(choice).toBeVisible()
  await choice.dblclick()
  await expect(tools.getByText('Placed c1000 in m10_00_00_00.')).toBeVisible()
  await expect(tools.getByText(/Double-click a model to place/)).toBeVisible()
  await project.picture(page, '0-models')
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Enemy/).dblclick()
  await expect(tree(/^\s*c1000_9000/)).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(tree(/^\s*c1000_9000/)).toHaveCount(0)
  await tool('Entity ID Assignments')
  await tools.getByRole('checkbox', { name: 'Hide unassigned' }).click()
  await expect(tools.getByText('Showing 1 of 9999 IDs')).toBeVisible()
  await tools.getByRole('button', { name: /10000001.*gate/ }).click()
  await expect(tree(/^\s*gate/)).toBeVisible()
  await tool('Connections')
  await button('Scan All Maps').click()
  await expect(button('Scan Again')).toBeVisible()
  await expect(tools.getByText(/1 back/)).toBeVisible()
  await expect(tools.getByText(/^From m60_44_50_00/)).toBeVisible()
  await project.picture(page, '1-connections')
  await tool('Vanilla Comparison')
  await button('Compare').click()
  const summary = tools.getByText('1 modified, 1 added, 1 removed.')
  await expect(summary).toBeVisible()
  await tab('Removed (1)').click()
  await expect(tools.getByText(/· garden$/)).toBeVisible()
  await button('Restore').click()
  await expect(tools.getByText(/The map was edited after this comparison/)).toBeVisible()
  await expect(button('Restore')).toBeDisabled()
  await button('Compare').click()
  await expect(tools.getByText('1 modified, 1 added, 0 removed.')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(tools.getByText(/The map was edited after this comparison/)).toBeVisible()
  await button('Compare').click()
  await expect(summary).toBeVisible()
  await project.picture(page, '2-vanilla')
  expect(errors).toEqual([])
})
