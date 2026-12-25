import { statSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The Behavior Editor of Armored Core VI. The files are made by crates/ed-havok/tests/bhv_ui.rs: two characters, of whose
// state machines one can't be read
test.describe('Behavior Editor of Armored Core VI', () => {
  const project = editorProject({
    name: 'havok-bhv-ui',
    editor: 'behavior',
    panels: 'bhv',
    files: '../../crates/ed-havok/tests/fixtures/ui_project_ac6',
    game: 9,
    enables: { EnableBehaviorEditor: true },
  })

  test('a state machine is searched, changed and saved', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const files = project.panel(page, 'files')
    const properties = project.panel(page, 'properties')
    const states = project.panel(page, 'states').getByRole('option')
    const changed = states.and(page.getByRole('option', { name: /^2 20 / }))
    const field = (path: string) => properties.locator(`[data-path="${path}"]`).getByRole('textbox')
    const tools = page.locator('[data-panel^="bhv/tools"]')

    await expect(states).toHaveCount(0)
    await files.getByRole('textbox').fill('w001')
    const file = files.getByRole('treeitem').filter({ hasText: 'v12 weapon' })
    await file.click()
    await expect(file).toHaveAttribute('aria-selected', 'true')
    await expect(states).toHaveCount(5)
    await expect(properties.getByText('5 states, 10 transitions')).toBeVisible()
    await project.picture(page, '1-file')

    // A state with its fields, and its bytes
    await states.and(page.getByRole('option', { name: /^2 13 / })).click()
    await expect(field('value/StateId')).toHaveValue('13')
    await field('value/StateId').fill('20')
    await field('value/StateId').press('Enter')
    await expect(changed).toHaveCount(1)
    await expect(properties.getByText('w001.bhv*')).toBeVisible()
    const bytes = properties.locator('[data-path="StateBody/hex"]')
    await bytes.locator('[data-at="0"]').click()
    await bytes.getByRole('textbox', { name: 's32' }).fill('1')
    await bytes.getByRole('textbox', { name: 's32' }).press('Enter')
    await expect(changed).toContainText('[1] TAE 3001')
    await bytes.scrollIntoViewIfNeeded()
    await project.picture(page, '2-state')

    // Where it leads to
    await page.getByRole('tab', { name: 'Transitions' }).click()
    const transitions = project.panel(page, 'transitions')
    await expect(transitions.getByText('Outgoing (3)')).toBeVisible()
    await transitions.getByRole('button', { name: 'Add Transition' }).click()
    await expect(transitions.getByText('Outgoing (4)')).toBeVisible()
    await transitions.getByRole('treeitem').first().click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Add Condition' }).click()
    await expect(field('value/ConditionType')).toHaveValue('0')
    await project.picture(page, '3-transitions')
    await page.keyboard.press('Control+z')
    await page.keyboard.press('Control+z')
    await expect(transitions.getByText('Outgoing (3)')).toBeVisible()

    // A state is deleted after a question
    await page.getByRole('tab', { name: 'States' }).click()
    await changed.click()
    await expect(changed).toHaveAttribute('aria-selected', 'true')
    await page.keyboard.press('Delete')
    const question = page.getByRole('dialog')
    await expect(question.getByText('transitions into it will be removed')).toBeVisible()
    await question.getByRole('button', { name: 'Delete', exact: true }).click()
    await expect(states).toHaveCount(4)
    await page.keyboard.press('Control+z')
    await expect(states).toHaveCount(5)

    const list = tools.getByRole('navigation')
    // The tools
    await list.getByRole('button', { name: 'Search', exact: true }).click()
    await tools.getByRole('combobox', { name: /^Search For/ }).click()
    await page.getByRole('option', { name: 'Condition type' }).click()
    await tools.getByRole('textbox', { name: 'Value' }).fill('43')
    await tools.getByRole('button', { name: 'Search', exact: true }).last().click()
    await expect(tools.getByRole('status')).toContainText('matches in')
    await project.picture(page, '4-search')
    await tools.getByRole('option').first().click()
    await expect(field('value/ConditionType')).toHaveValue('43')
    await list.getByRole('button', { name: 'Used By', exact: true }).click()
    await tools.getByRole('button', { name: 'Find Selected Reference' }).click()
    await expect(tools.getByRole('status').last()).toContainText('SpEffectParam row -1000')
    await list.getByRole('button', { name: 'Problems', exact: true }).click()
    await tools.getByRole('button', { name: 'Check', exact: true }).click()
    await expect(tools.getByRole('status').last()).toContainText('0 errors')
    await project.picture(page, '5-tools')

    await page.keyboard.press('Control+s')
    await expect
      .poll(() => statSync(project.path('chr/c0000.behbnd.dcx'), { throwIfNoEntry: false })?.size)
      .toBeTruthy()
    await expect(files.getByText('*')).toHaveCount(0)
    expect(problems).toEqual([])
  })
})
