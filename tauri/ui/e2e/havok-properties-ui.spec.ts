import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The Properties window of a behavior: what is found, changed, picked, put back and saved
test.describe('Havok properties', () => {
  const project = editorProject({
    name: 'havok-properties-ui',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('an object is changed, put back and saved', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const panel = project.panel(page, 'properties')
    const contents = project.panel(page, 'contents')
    const row = (path: string) => panel.locator(`[data-path="${path}"]`)
    const select = async (name: string) => {
      await contents.getByRole('textbox').fill(name)
      const node = contents.getByRole('treeitem', { name: new RegExp(`^${name}`) }).first()
      await node.click()
      await expect(node).toHaveAttribute('aria-selected', 'true')
    }

    await expect(panel.getByText('No source file is selected.')).toBeVisible()
    await project.row(page, 'files', 'c9997').click()
    await project.panel(page, 'categories').getByText('All Objects', { exact: true }).click()
    await expect(row('m_namedVariants')).toBeVisible()

    // A clip: its numbers, and what the project doesn't have
    await select('a000_000000')
    await expect(panel.getByText('hkbClipGenerator', { exact: true })).toBeVisible()
    await expect(row('m_animationName').getByText('No animation file')).toBeVisible()
    const speed = row('m_playbackSpeed').getByRole('textbox')
    await speed.fill('1.5')
    await speed.press('Enter')
    await expect(panel.getByText('c9997.hkx*')).toBeVisible()
    await project.picture(page, '1-clip')
    await row('m_playbackSpeed').getByRole('rowheader').click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Reset to Vanilla' }).click()
    await expect(speed).toHaveValue('1')
    await panel.getByRole('button', { name: 'Set to Free ID' }).click()
    await expect(row('m_animationInternalId').getByRole('textbox')).toHaveValue('18')
    await row('#name').getByRole('textbox').fill('Standing')
    await row('#name').getByRole('textbox').press('Enter')
    await expect(row('#name').getByRole('textbox')).toHaveValue('Standing')

    // An event is picked by its name
    await select('Root_SM')
    const event = row('m_randomTransitionEventId')
    await event.getByRole('combobox').click()
    await page.getByRole('option').filter({ hasText: 'W_Turn' }).click()
    await expect(event.getByRole('textbox')).toHaveValue('4')
    await project.picture(page, '2-states')
    await panel.getByRole('textbox', { name: /^Search/ }).fill('val:W_')
    await expect(row('m_startStateId')).toHaveCount(0)
    await panel.getByRole('textbox', { name: /^Search/ }).fill('startstate')
    await expect(row('m_startStateId')).toBeVisible()
    await expect(event).toHaveCount(0)

    await page.keyboard.press('Control+s')
    await expect(panel.getByText('c9997.hkx*')).toHaveCount(0)
    await project.picture(page, '3-saved')
    expect(problems).toEqual([])
  })
})
