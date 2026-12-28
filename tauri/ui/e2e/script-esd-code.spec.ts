import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The Code window of the Talk Script Editor, on the project of script-esd-ui
const project = editorProject({
  name: 'script-esd-code',
  editor: 'esd',
  files: '../../crates/ed-esd/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableEsdEditor: true },
})

test('a talk script is edited as text', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const files = panel('files')
  const file = (name: string) => files.getByRole('treeitem').filter({ hasText: name })
  const machine = (name: string) => project.row(page, 'machines', name)
  await expect(panel('machines').getByText('Select a file.')).toBeVisible({ timeout: 30_000 })
  await file('m30_00_00_00').click()
  await page.keyboard.press('ArrowRight')
  await file('t300000').click()
  await expect(panel('machines').getByRole('option')).toHaveCount(2)

  await page.getByRole('tab', { name: 'Code' }).click()
  const code = panel('code')
  const script = code.getByRole('textbox', { name: 'Code' })
  await expect(code.getByText('2 machines')).toBeVisible()
  await expect(script.getByText('SetEventFlag').first()).toBeVisible()
  await project.picture(page, '1-code')
  await script.getByText('SetEventFlag').first().hover()
  await expect(page.getByText('Command 1:11')).toBeVisible()
  await project.picture(page, '2-hover')

  // A wrong line stays, and the text says where
  await script.getByText('TalkToPlayer').click()
  await page.keyboard.press('End')
  await page.keyboard.type(' x')
  await expect(code.getByText('Not applied')).toBeVisible()
  await code.getByText('2 machines').click()
  const problem = code.getByRole('button', { name: /^Line 8, column/ })
  await expect(problem).toBeVisible()
  await project.picture(page, '3-problem')
  await problem.click()
  await page.keyboard.press('End')
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Enter')
  await page.keyboard.type('# opens the gate\nSetEventF')
  await expect(page.getByRole('option', { name: 'SetEventFlag', exact: true })).toBeVisible()
  await project.picture(page, '4-suggestions')
  await page.keyboard.press('Enter')
  await page.keyboard.type('(72, On)')
  const path = project.path('script/talk/m30_00_00_00.talkesdbnd.dcx')
  // Saving applies it first. Until now only the game has the file
  await page.keyboard.press('Control+s')
  await expect
    .poll(() => {
      try {
        return readFileSync(path).length
      } catch {
        return 0
      }
    })
    .toBeGreaterThan(0)
  await expect(code.getByText('Not applied')).toHaveCount(0)

  // The other panels follow the caret, and the script follows them
  await expect(machine('x0')).toHaveAttribute('aria-selected', 'false')
  await script.getByText('Off').click()
  await expect(machine('x0')).toHaveAttribute('aria-selected', 'true')
  await script
    .getByText('x0', { exact: true })
    .first()
    .click({ modifiers: ['ControlOrMeta'] })
  await expect(machine('x0')).toHaveAttribute('aria-selected', 'true')
  await page.getByRole('tab', { name: 'States' }).click()
  await machine('4 states').click()
  await expect(panel('states').getByText('opens the gate')).toBeVisible()
  await expect(panel('states').getByRole('option').filter({ hasText: '72' })).toBeVisible()
  await project.picture(page, '5-states')
  expect(problems).toEqual([])
})
