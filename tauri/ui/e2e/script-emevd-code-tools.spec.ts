import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The tools of the EMEVD Editor and its Code window, on the project of script-emevd-ui
const project = editorProject({
  name: 'script-emevd-code-tools',
  editor: 'emevd',
  files: '../../crates/ed-emevd/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableEmevdEditor: true },
})

test('a file is searched, changed, checked and written as a script', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const tools = page.locator('[data-panel^="emevd/tools"]')
  const button = (name: string | RegExp) => tools.getByRole('button', { name })
  const field = (name: string) => tools.getByRole('textbox', { name })
  const choose = async (tool: RegExp) => {
    await tools.getByRole('combobox').first().click()
    await page.getByRole('option', { name: tool }).click()
  }
  const results = tools.getByRole('listbox').getByRole('option')
  const blocks = panel('script').getByRole('option')

  await row('files', 'm10_00_00_00').click()
  await row('events', '10002000').click()
  await expect(panel('script').getByText('10 instructions, 1 parameters')).toBeVisible()

  // Where a value is, also in a call
  await choose(/: Search$/)
  await field('Value').fill('71')
  await page.keyboard.press('Enter')
  await expect(results).toHaveCount(2)
  await project.picture(page, '1-search')
  await results.first().click()
  await expect(panel('script').getByText('Event 0', { exact: true })).toBeVisible()

  // Who starts the event
  await row('events', '10002000').click()
  await choose(/: Used By$|: Called By$/)
  await expect(results).toHaveCount(1)
  await project.picture(page, '2-callers')

  // Another value in all of them, after a look
  await choose(/: Mass Edit$/)
  await project.picture(page, '3-mass-edit')

  await choose(/: Problems$/)
  await expect(results).toHaveCount(2)
  await project.picture(page, '4-problems')

  await choose(/: Templates$/)
  await expect(tools.getByText('Bosses (3)')).toBeVisible()
  await project.picture(page, '5-templates')
  await choose(/: Palette$|: Instruction Palette$/)
  await expect(tools.getByText('Condition - System')).toBeVisible()
  await project.picture(page, '6-palette')

  // The file as a script, at the event that is selected
  await page.getByRole('tab', { name: 'Code' }).click()
  const script = panel('code').getByRole('textbox', { name: 'Code' })
  await expect(script.getByText('10002000 default')).toBeVisible()
  await project.picture(page, '7-code')
  await panel('code').getByText('Goods', { exact: true }).click()
  await page.keyboard.press('End')
  await page.keyboard.type('x')
  await expect(panel('code').getByText('Not applied')).toBeVisible()
  await panel('code').getByText('m10_00_00_00', { exact: true }).click()
  const problem = panel('code').getByRole('button', { name: /^Line 7, column/ })
  await expect(problem).toBeVisible()
  await project.picture(page, '8-problem')
  await problem.click()
  await page.keyboard.press('End')
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Enter')
  await page.keyboard.type('# only one\nEndUncond')
  await expect(page.getByRole('option', { name: /^EndUnconditionally/ })).toBeVisible()
  await project.picture(page, '9-suggestions')
  await page.keyboard.press('Enter')
  await page.keyboard.type('(End)')
  const path = project.path('event/m10_00_00_00.emevd.dcx')
  const before = readFileSync(path)
  // Saving applies it first
  await page.keyboard.press('Control+s')
  await expect.poll(() => readFileSync(path).equals(before)).toBe(false)
  await expect(panel('code').getByText('Not applied')).toHaveCount(0)
  await page.getByRole('tab', { name: 'Script' }).click()
  await expect(panel('script').getByText('11 instructions, 1 parameters')).toBeVisible()
  await expect(blocks.filter({ hasText: 'only one' }).or(panel('script').getByText('only one'))).toBeVisible()
  await project.picture(page, '10-script')
  expect(problems).toEqual([])
})
