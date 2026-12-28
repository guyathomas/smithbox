import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Lua Editor, from the project to the saved file. The files are made by
// crates/ed-lua/tests/editor.rs
const project = editorProject({
  name: 'script-lua-editor',
  editor: 'lua',
  files: '../../crates/ed-lua/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableLuaEditor: true },
})

test('from a project to the saved script', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 960 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const panel = project.panel(page, 'script')
  const tools = page.locator('[data-panel^="lua/tools"]')
  const script = panel.getByRole('textbox', { name: 'Script' })
  const file = (name: string) => files.getByRole('treeitem').filter({ hasText: name })
  await expect(panel.getByText('No script selected.')).toBeVisible({ timeout: 30_000 })

  // A binder with one script is that script, and one that can't be read says why
  await file('213000_battle').click()
  await expect(panel.getByText("The binder couldn't be read.")).toBeVisible()
  await file('430000_battle').click()
  await expect(script.getByText('AddSubGoal').first()).toBeVisible()
  await expect(panel.getByText('(decompiled)')).toBeVisible()
  await project.picture(page, '1-script')

  // What a name of the game means
  await script.getByText('GetDist').hover()
  await expect(page.getByText(/^ai:GetDist\(/).first()).toBeVisible()
  await project.picture(page, '2-hover')

  // Typing, with what the library has
  await panel.getByRole('button', { name: 'Edit', exact: true }).click()
  await script.getByText('AddSubGoal').first().click()
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('COMMON_Init')
  await expect(page.getByRole('option', { name: /COMMON_Initialize/ })).toBeVisible()
  await project.picture(page, '3-suggestions')
  await page.keyboard.press('Enter')
  await page.keyboard.type('(ai')
  await expect(panel.getByText('Not applied')).toBeVisible()
  await panel.getByRole('button', { name: 'Read', exact: true }).click()
  await expect(file('430000_battle')).toContainText('*')
  const problem = panel.getByRole('button', { name: /^Line \d+, column/ })
  await expect(problem).toBeVisible()
  await project.picture(page, '4-problem')

  // One step back, and a line that is right
  await page.keyboard.press('Control+z')
  await expect(problem).toBeHidden()
  await expect(script.getByText('COMMON_Initialize')).toBeHidden()
  await panel.getByRole('button', { name: 'Edit', exact: true }).click()
  await script.getByText('AddSubGoal').first().click()
  await page.keyboard.press('ControlOrMeta+End')
  await page.keyboard.type('KNIGHT = 7')
  await page.keyboard.press('Control+s')
  await expect(file('430000_battle')).not.toContainText('*')
  await expect(panel.getByText('(text)')).toBeVisible()

  // A copy with its goal, which reaches into the library
  await file('430000_battle').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Duplicate Script...' }).click()
  const box = page.getByRole('dialog', { name: 'Duplicate Script' })
  const goal = box.getByRole('textbox', { name: 'Goal ID' })
  // The suggestion comes a moment after the dialog, and would be in the middle of what is typed
  await expect(goal).toHaveValue('430001')
  await goal.fill('430500')
  await expect(box.getByText('GOAL_Knight430500_Battle = 430500', { exact: false })).toBeVisible()
  await project.picture(page, '5-copy')
  await box.getByRole('button', { name: 'Duplicate' }).click()
  await expect(file('430500_battle')).toHaveAttribute('aria-selected', 'true')
  await expect(script.getByText('Knight430500_Act01').first()).toBeVisible()
  await page.keyboard.press('Control+s')
  const path = project.path('script/430500_battle.luabnd.dcx')
  await expect.poll(() => existsSync(path)).toBe(true)

  // Every script with a word, and one of the lines
  await tools.getByRole('button', { name: 'Global Search', exact: true }).click()
  await tools.getByRole('textbox', { name: 'Search For' }).fill('GetDist')
  await page.keyboard.press('Enter')
  await expect(tools.getByRole('status')).toHaveText('4 lines in 3 scripts')
  await tools.getByRole('treeitem').filter({ hasText: 'ai:GetDist(2)' }).click()
  await expect(panel.getByText('m30_00_00_00 / 500100_battle.lua')).toBeVisible()
  await expect(file('500100_battle.lua')).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, '6-search')

  // Where a function of the library is
  await tools.getByRole('button', { name: 'Act Outline', exact: true }).click()
  await tools.getByRole('button', { name: 'Rat500100Battle_Activate' }).click()
  await file('430500_battle').click()
  await tools.getByRole('tab', { name: 'SpEffects' }).click()
  await expect(tools.getByRole('button', { name: '5020' })).toBeVisible()
  await project.picture(page, '7-outline')

  // Gone with the next save
  await file('430500_battle').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Delete Script' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete Script' }).click()
  await expect(file('430500_battle')).toBeHidden()
  await page.keyboard.press('Control+s')
  await expect.poll(() => existsSync(path)).toBe(false)
  expect(problems).toEqual([])
})
