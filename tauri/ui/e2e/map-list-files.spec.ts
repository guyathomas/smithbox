import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The files that list something for each map. They are made by crates/ed-maptools/tests/list_files.rs
const project = editorProject({
  name: 'map-list-files',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/list_files_project',
  game: 9,
  enables: { EnableMapEditor: true },
})

test('load lists, entry file lists, part tokens and AI threads are edited and saved', async ({ page }) => {
  test.setTimeout(120_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1300 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const contents = project.panel(page, 'contents')
  const tools = page.locator('[data-panel^="map/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const field = (name: string) => tools.getByRole('textbox', { name, exact: true })
  const menuItem = (name: RegExp) => page.locator('.kit-popup').getByRole('menuitem', { name })

  await maps.getByRole('textbox').fill('m01_00_00_00')
  await maps.getByRole('option', { name: /m01_00_00_00/ }).click({ button: 'right' })
  await menuItem(/^Load Map( |$)/).click()
  await expect(contents.getByRole('treeitem', { name: /^\s*Part/ })).toBeVisible({ timeout: 30_000 })

  // An entry of a load list is turned on, and the text shows it
  await button('Map Lists').click()
  await tools.getByRole('checkbox', { name: 'Loaded: 4' }).click()
  await field('Path: 2').fill('map:/MapStudio/m01_00_00_00.msb')
  await page.keyboard.press('Tab')
  await expect(field('Path: 4')).toHaveValue('map:/MapStudio/m11_00_00_00.msb')
  await project.picture(page, '1-load-list')
  await tools.getByRole('tab', { name: 'Raw Text' }).click()
  await expect(tools.locator('.cm-content')).toContainText('map:/MapStudio/m01_00_00_00.msb')
  await button('Save').click()
  await expect(button('Save')).toBeDisabled()

  // A path that no other list has is added without a hash
  await tools.getByRole('tab', { name: 'Entry File Lists' }).click()
  await tools.getByRole('textbox', { name: /^Search by name/ }).fill('0100000999')
  await tools.getByRole('option', { name: /e0100000999/ }).click()
  await expect(tools.getByText('chr:/c1000')).toBeVisible()
  await field('Path').fill('chr:/c9999')
  await button('Add Without Hash').click()
  await expect(tools.getByText('Entries (2)')).toBeVisible()
  await project.picture(page, '2-entry-list')
  const list = project.path('map/entryfilelist/e010000/e0100000999.entryfilelist')
  const before = readFileSync(list)
  await button('Save').click()
  await expect(async () => expect(readFileSync(list).equals(before)).toBe(false)).toPass()

  // The tokens of the map's enemies
  await tools.getByRole('tab', { name: 'Part Token Lists' }).click()
  await expect(tools.getByText(/differs from the loaded map/)).toBeVisible()
  await button('Fill from Map').click()
  await expect(tools.getByText(/matches the 3 enemies/)).toBeVisible()
  await project.picture(page, '3-tokens')
  await tools.getByRole('button', { name: 'c4', exact: true }).click()
  await expect(contents.getByRole('treeitem', { name: /^\s*c4/ })).toHaveAttribute('aria-selected', 'true')
  await button('Revert').click()
  await expect(tools.getByText(/differs from the loaded map/)).toBeVisible()

  // Rows for the enemies
  await button('AI Thread Info').click()
  await tools.getByRole('textbox', { name: /^Search by mission/ }).fill('0010')
  await tools.getByRole('option', { name: /0010/ }).click()
  await expect(tools.getByText('Entries (1)')).toBeVisible()
  await button('Make Rows from Maps').click()
  await expect(tools.getByText('Entries (3)')).toBeVisible()
  await field('Slot / 12: 2').fill('12')
  await page.keyboard.press('Tab')
  await expect(field('Slot / 12: 2')).toHaveAttribute('aria-invalid', 'true')
  await field('Slot / 12: 2').fill('11')
  await page.keyboard.press('Tab')
  await expect(field('Slot / 12: 2')).toHaveValue('11')
  await project.picture(page, '4-threads')

  // The save of the editor writes them too
  const threads = project.path('map/aithreadinfo/0010.aith.dcx')
  const old = readFileSync(threads)
  await contents.getByRole('treeitem', { name: /^\s*c4/ }).click()
  await page.keyboard.press('Control+s')
  await expect(async () => expect(readFileSync(threads).equals(old)).toBe(false)).toPass()
  expect(problems).toEqual([])
})
