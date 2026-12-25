import { expect, test, type Locator, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

/** Drags from the middle of one to the middle of the other. */
async function drag(page: Page, from: Locator, to: Locator) {
  const [a, b] = [(await from.boundingBox())!, (await to.boundingBox())!]
  await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2)
  await page.mouse.down()
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 5 })
  await page.mouse.up()
}

// The graph of a state machine, on the small behavior of the other tests
test.describe('Graph of a state machine', () => {
  const project = editorProject({
    name: 'havok-node-graph',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('it follows the selection, and its links are edited', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    await project.row(page, 'files', 'c9997').click()
    const contents = project.panel(page, 'contents')
    await expect(contents.getByRole('tree')).toBeVisible()
    await page.getByRole('tab', { name: 'Graph' }).click()
    const graph = project.panel(page, 'graph')
    const state = (name: string) => graph.getByRole('option', { name: new RegExp(`^${name}`) }).first()
    await expect(state('Locomotion')).toBeVisible()
    await project.picture(page, '1-root')

    // The state machine that a state plays, and back
    await state('Locomotion').dblclick()
    await expect(state('Turn')).toBeVisible()
    await expect(graph.getByRole('navigation')).toContainText('Root_SM')
    await state('Move').click()
    await expect(state('Move')).toHaveAttribute('aria-selected', 'true')
    const properties = project.panel(page, 'properties')
    await expect(properties.locator('[data-path="m_name"]').getByRole('textbox')).toHaveValue('Move')
    await page.keyboard.press('-')
    await expect(graph.getByText('Any state', { exact: true })).toBeVisible()
    await project.picture(page, '2-nested')

    // A link is made by dragging, and its transitions are edited
    await graph.getByRole('textbox', { name: 'Find state' }).fill('turn')
    await expect(state('Turn')).toHaveAttribute('aria-selected', 'true')
    const lines = graph.locator('[data-hit="link"]')
    const before = await lines.count()
    await drag(page, state('Turn').locator('[data-hit="port"]'), state('Move'))
    const dialog = page.getByRole('dialog')
    await expect(dialog).toBeVisible()
    await project.picture(page, '3-add')
    await dialog.getByRole('combobox', { name: /^Event/ }).click()
    await page
      .getByRole('option', { name: /W_Move/ })
      .first()
      .click()
    await dialog.getByRole('button', { name: 'Apply' }).click()
    await expect(dialog).toHaveCount(0)
    await expect(lines).toHaveCount(before + 1)
    const made = graph.locator('[data-hit="link"]').last()
    await made.dispatchEvent('click')
    await expect(properties.getByText('Transition 0')).toBeVisible()
    await expect(properties.locator('[data-path="0.m_eventId"]')).toContainText('W_Move')
    await project.picture(page, '4-link')
    await page.keyboard.press('Control+z')
    await expect(lines).toHaveCount(before)

    // A wildcard is only a link as long as its event is looked for
    await graph.getByRole('textbox', { name: 'Highlight event' }).fill('State00')
    await expect(lines).toHaveCount(before + 1)
    await project.picture(page, '5-highlight')
    await graph.getByRole('button', { name: 'Back', exact: true }).click()
    await expect(state('Locomotion')).toBeVisible()
    expect(problems).toEqual([])
  })
})

// The graph of a state machine of Armored Core VI, which is of another kind
test.describe('Graph of a state machine of Armored Core VI', () => {
  const project = editorProject({
    name: 'havok-node-graph-ac6',
    editor: 'behavior',
    panels: 'bhv',
    files: '../../crates/ed-havok/tests/fixtures/ui_project_ac6',
    game: 9,
    enables: { EnableBehaviorEditor: true },
  })

  test('transitions are added and led elsewhere', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const files = project.panel(page, 'files')
    await files.getByRole('textbox').fill('w001')
    await files.getByRole('treeitem').filter({ hasText: 'v12 weapon' }).click()
    await expect(project.panel(page, 'states').getByRole('option')).toHaveCount(5)
    await page.getByRole('tab', { name: 'Graph' }).click()
    const graph = project.panel(page, 'graph')
    const state = (index: number) => graph.getByRole('option', { name: new RegExp(`^\\[${index}\\]`) })
    await expect(graph.getByRole('listbox').getByRole('option')).toHaveCount(5)
    await project.picture(page, '1-all')

    await state(2).click()
    await expect(state(2)).toHaveAttribute('aria-selected', 'true')
    const ports = state(2).locator('[data-hit="port"]')
    await expect(ports).toHaveCount(4)
    await project.picture(page, '2-selected')
    await drag(page, ports.last(), state(0))
    await expect(ports).toHaveCount(5)
    await expect(state(2)).toContainText('#3 → 0')
    await page.keyboard.press('Control+z')
    await expect(ports).toHaveCount(4)
    await drag(page, ports.first(), state(1))
    await expect(state(2)).toContainText('#2 → 1')
    await expect(ports).toHaveCount(4)
    await page.keyboard.press('Control+z')
    await expect(state(2)).not.toContainText('#2 → 1')
    await graph.getByRole('combobox').click()
    await page.getByRole('option', { name: /1 step/ }).click()
    await expect(state(2)).toBeVisible()
    await project.picture(page, '3-steps')
    expect(problems).toEqual([])
  })
})
