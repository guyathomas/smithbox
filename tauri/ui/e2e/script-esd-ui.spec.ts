import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Talk Script Editor, from the project to the saved file. The files are made by
// crates/ed-esd/tests/ui.rs
const project = editorProject({
  name: 'script-esd-ui',
  editor: 'esd',
  files: '../../crates/ed-esd/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableEsdEditor: true },
})

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const menu = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const files = panel('files')
  const file = (name: string) => files.getByRole('treeitem').filter({ hasText: name })
  const machine = (name: string) => project.row(page, 'machines', name)
  const states = panel('states')
  const properties = panel('properties')
  const blocks = states.getByRole('option')
  await expect(panel('machines').getByText('Select a file.')).toBeVisible({ timeout: 30_000 })

  // A binder that can't be read, and one that can
  const search = files.getByRole('search').getByRole('textbox')
  await search.fill('m3+talkesdbnd')
  await file('m32_00_00_00').click()
  await expect(panel('machines').getByText("The file couldn't be read.")).toBeVisible()
  await file('m30_00_00_00').click()
  await page.keyboard.press('ArrowRight')
  await search.fill('')
  await file('t300000').click()
  await expect(panel('machines').getByRole('option')).toHaveCount(2)
  await expect(states.getByText('4 states', { exact: false })).toBeVisible()
  await expect(blocks.first()).toBeVisible()
  await project.picture(page, '1-machine')

  // A value in its box
  const set = blocks.filter({ hasText: 'SetEventFlag' }).first()
  await set.getByText('70', { exact: true }).click()
  const box = page.getByRole('dialog')
  await box.getByRole('textbox').fill('72')
  await project.picture(page, '2-value')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Escape')
  await expect(set.getByText('72', { exact: true })).toBeVisible()
  await expect(properties.getByText('SetEventFlag').first()).toBeVisible()
  await expect(file('m30_00_00_00')).toContainText('*')

  // A copy with the keyboard, and back
  const count = await blocks.count()
  await states.getByRole('listbox').focus()
  await page.keyboard.press('Control+d')
  await expect(blocks).toHaveCount(count + 1)
  await project.picture(page, '3-copy')
  await page.keyboard.press('Control+z')
  await expect(blocks).toHaveCount(count)

  // A test as text
  const wait = blocks.filter({ hasText: 'GetEventFlag' })
  await wait.click({ position: { x: 4, y: 6 } })
  await expect(wait).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('F2')
  const text = box.getByRole('textbox')
  await expect(text).toHaveValue('GetEventFlag(70) == 1')
  await text.fill('GetEventFlag(70')
  await expect(box.getByRole('status')).toContainText('at character')
  await project.picture(page, '4-text')
  await text.fill('GetEventFlag(75) == 1')
  await expect(box.getByRole('status')).toContainText('bytes')
  await page.keyboard.press('Enter')
  await expect(wait.getByText('75', { exact: true })).toBeVisible()
  await project.picture(page, '5-transition')

  // A comment
  await wait.click({ button: 'right', position: { x: 4, y: 6 } })
  await project.picture(page, '6-menu')
  await menu('Add Comment').click()
  const comment = states.getByRole('textbox', { name: 'Edit Comment' })
  await expect(comment).toBeFocused()
  await comment.fill('Nobody knows')
  await blocks.first().click({ position: { x: 4, y: 6 } })
  await expect(states.getByRole('button', { name: 'Nobody knows' })).toBeVisible()

  // To the machine that a call runs, and back
  await blocks
    .filter({ hasText: 'x0' })
    .first()
    .dblclick({ position: { x: 4, y: 6 } })
  await expect(machine('x0')).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, '7-sub')
  await states.getByRole('button', { name: 'Back' }).click()
  await expect(blocks.filter({ hasText: 'SetEventFlag' }).first()).toBeVisible()

  // The states one after the other, instead of as code
  await states.getByRole('button', { name: 'Options' }).first().click()
  await page.getByRole('menuitemcheckbox', { name: 'Structured view' }).click()
  await page.keyboard.press('Escape')
  await expect(states.getByText('on entry').first()).toBeVisible()
  await project.picture(page, '8-states')

  // A copy of the ESD under another name
  await file('t300000').click({ button: 'right' })
  await menu('Duplicate ESD').click()
  await expect(box.getByRole('textbox')).not.toHaveValue('')
  await box.getByRole('textbox').fill('t300700')
  await project.picture(page, '9-copy')
  await box.getByRole('button', { name: 'Duplicate' }).click()
  await expect(file('t300700')).toBeVisible()

  // Save
  const path = project.path('script/talk/m30_00_00_00.talkesdbnd.dcx')
  expect(existsSync(path)).toBe(false)
  await page.keyboard.press('Control+s')
  await expect(file('m30_00_00_00')).not.toContainText('*')
  await expect.poll(() => existsSync(path)).toBe(true)
  await project.picture(page, '10-saved')
  expect(problems).toEqual([])
})
