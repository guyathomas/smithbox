import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// What the menus and dialogs of the Behavior Editor do to a behavior
test.describe('Actions on a behavior', () => {
  const project = editorProject({
    name: 'havok-behavior-actions-ui',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('clips, states, events and variables are added, copied and deleted', async ({ page }) => {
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
    const item = (name: string | RegExp) => page.getByRole('menuitem', { name })
    const dialog = page.getByRole('dialog')
    const apply = async () => {
      await dialog.getByRole('button', { name: 'Apply' }).click()
      await expect(dialog).toHaveCount(0)
    }

    await project.row(page, 'files', 'c9997').click()
    await choose('Animation Selectors')
    await row(/^Attack3050_CMSG/).click()

    // A new action like the one that is selected, with all that it needs
    await row(/^Attack3050_CMSG/).click({ button: 'right' })
    await item('New Action...').click()
    await expect(dialog).toHaveAccessibleName('New Action')
    await dialog.getByRole('textbox', { name: 'State name' }).fill('Roar')
    await dialog.getByRole('textbox', { name: 'Animation ID' }).fill('3070')
    await page.keyboard.press('Tab')
    await expect(dialog.getByRole('textbox', { name: 'Name of the event' })).toHaveValue('W_Roar')
    await expect(dialog.getByText('a020_003070')).toBeVisible()
    await project.picture(page, '1-new-action')
    await apply()
    await expect(row(/^Attack3050_CMSG_New/)).toHaveAttribute('aria-selected', 'true')
    await choose('Events')
    await contents.getByRole('textbox').fill('W_Roar')
    await expect(row(/W_Roar/)).toBeVisible()
    await contents.getByRole('textbox').fill('')

    // Deleting it again by the key says what goes with it
    await choose('Animation Selectors')
    await row(/^Attack3050_CMSG_New/).click()
    await page.keyboard.press('Delete')
    await expect(dialog.getByText(/State Roar/)).toBeVisible()
    await project.picture(page, '2-delete')
    await apply()
    await expect(row(/^Attack3050_CMSG_New/)).toHaveCount(0)
    await page.keyboard.press('Control+z')
    await expect(row(/^Attack3050_CMSG_New/)).toBeVisible()

    // A clip for another category
    await row(/^Shared/).click()
    // The outline button uses the selection shown in the path above the fields.
    await expect(properties.getByRole('navigation').getByRole('button', { name: 'Turn_Layer' })).toBeVisible()
    await expect(properties.getByRole('textbox', { name: 'm_name', exact: true })).toHaveValue('Shared')
    await properties.getByRole('button', { name: 'Show in Outline' }).click()
    await expect(node(/^Shared \[anim 9000\]/)).toHaveAttribute('aria-selected', 'true')
    await node(/^Shared \[anim 9000\]/).click({ button: 'right' })
    await project.picture(page, '3-menu')
    await item('Add Animation...').click()
    const category = dialog.getByRole('textbox', { name: 'Category' })
    await category.fill('20')
    await page.keyboard.press('Tab')
    await dialog.getByRole('button', { name: 'Use 21' }).click()
    await expect(category).toHaveValue('21')
    await apply()
    await expect(node(/^a021_009000/)).toHaveAttribute('aria-selected', 'true')

    // It is bound to a variable, and let go again
    await node(/^a021_009000/).click({ button: 'right' })
    await item('Bind Variable...').click()
    await dialog.getByRole('combobox', { name: /^Variable/ }).click()
    await page.getByRole('option', { name: /^0: / }).click()
    await project.picture(page, '4-bind')
    await apply()
    await node(/^a021_009000/).click({ button: 'right' })
    await item('Remove Binding').click()
    await item(/^startTime/).click()
    await expect(page.getByRole('menu')).toHaveCount(0)

    // Copies go where the first one is
    await choose('State Machines')
    await row(/^Attack_SM/).click()
    await page.keyboard.press('Control+c')
    await page.keyboard.press('Control+v')
    await expect(row(/^Attack_SM/)).toHaveCount(2)

    await choose('Variables')
    await contents.getByRole('button', { name: 'Add Variable...' }).click()
    await dialog.getByRole('textbox', { name: 'Variable name' }).fill('Speed')
    await dialog.getByRole('combobox', { name: /^Type/ }).click()
    await page.getByRole('option', { name: 'VARIABLE_TYPE_REAL' }).click()
    await apply()
    await expect(row(/: Speed/)).toHaveAttribute('aria-selected', 'true')

    // An event is taken out of a field that names it
    await choose('Events')
    await row(/^3: W_Move/).click()
    const uses = properties.getByRole('option', { name: /^Transition/ })
    await uses.first().click({ button: 'right' })
    await item('Delete Transition').click()
    await expect(row(/^3: W_Move →/)).toHaveCount(0)
    await contents.getByRole('button', { name: 'Delete Event...' }).click()
    await expect(dialog.getByText('Scripts (HKS)')).toBeVisible()
    await project.picture(page, '5-delete-event')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    expect(problems).toEqual([])
  })
})
