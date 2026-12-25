import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// What the Behavior Editor shows of a behavior: its outline, the lists, and what uses what
test.describe('Views of a behavior', () => {
  const project = editorProject({
    name: 'havok-behavior-views-ui',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('nodes, animations, events and variables lead to each other', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const contents = project.panel(page, 'contents')
    const properties = project.panel(page, 'properties')
    const node = (name: RegExp) => contents.getByRole('treeitem', { name })
    const row = (name: RegExp) => contents.getByRole('option', { name })
    const choose = (name: string) => project.panel(page, 'categories').getByText(name, { exact: true }).click()
    const path = properties.getByRole('navigation')

    await expect(project.panel(page, 'categories').getByText(/^Select a behavior file/)).toBeVisible()
    await project.row(page, 'files', 'c9997').click()
    await expect(node(/^Root_SM/)).toBeVisible()
    await expect(properties.getByText('No entry selected.')).toBeVisible()

    // The outline: closed and opened, and back to what was selected
    await node(/^Root_SM/).click()
    await expect(properties.getByText('hkbStateMachine', { exact: true })).toBeVisible()
    await page.keyboard.press('ArrowRight')
    await node(/^Locomotion \[id 0\]/).click()
    await expect(path.getByRole('button', { name: 'Root_SM' })).toBeVisible()
    await page.keyboard.press('Alt+ArrowLeft')
    await expect(node(/^Root_SM/)).toHaveAttribute('aria-selected', 'true')
    await page.keyboard.press('Alt+ArrowRight')
    await expect(node(/^Locomotion \[id 0\]/)).toHaveAttribute('aria-selected', 'true')
    await project.picture(page, '1-outline')

    // A selector of the table is shown in the outline, and what refers to it
    await choose('Animations')
    await expect(row(/^Attack3050_CMSG 3050/)).toBeVisible()
    await contents.getByRole('checkbox', { name: 'Missing files only' }).check()
    await row(/^Shared 9000/).click()
    await expect(properties.getByText('CustomManualSelectorGenerator', { exact: true })).toBeVisible()
    await project.picture(page, '2-animations')
    await properties.getByRole('button', { name: 'Show in Outline' }).click()
    await expect(node(/^Shared \[anim 9000\]/)).toHaveAttribute('aria-selected', 'true')
    await expect(properties.getByText('Used By (1)')).toBeVisible()

    // An event: renamed, and followed to the state that it leads to
    await choose('Events')
    await contents.getByRole('textbox').fill('W_Move')
    await row(/^3: W_Move/).click()
    await expect(properties.locator('[data-path="index"]')).toBeVisible()
    const name = properties.locator('[data-path="name"]').getByRole('textbox')
    await name.fill('W_Walk')
    await name.press('Enter')
    await contents.getByRole('textbox').fill('')
    await expect(row(/^3: W_Walk/)).toBeVisible()
    await project.picture(page, '3-events')
    await properties.getByRole('option', { name: /^Transition/ }).click()
    await expect(node(/^Move \[id 1\]/)).toHaveAttribute('aria-selected', 'true')
    await page.keyboard.press('Control+z')
    await choose('Events')
    await expect(row(/^3: W_Move/)).toBeVisible()

    await choose('Variables')
    await row(/^0: /).click()
    await expect(properties.locator('[data-path="value"]')).toBeVisible()
    await project.picture(page, '4-variables')

    await choose('Modifiers')
    await row(/^LookAt/).click()
    await expect(properties.getByText('Held by Modifiers, in Turn_Modifier')).toBeVisible()
    await row(/^LookAt/).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Show in Outline' }).click()
    await expect(node(/^LookAt/)).toHaveAttribute('aria-selected', 'true')
    await project.picture(page, '5-modifiers')

    await choose('All Objects')
    await expect(node(/^hkRootLevelContainer/)).toBeVisible()
    expect(problems).toEqual([])
  })
})
