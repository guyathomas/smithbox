import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { approveRetry, editorProject } from './editor-project'

// The tree of an effect, its values and its curves, from a click to a save. The file is made by
// crates/ed-fx/tests/ui_tree.rs: 300 starts 507023, and 301 has curves
const project = editorProject({
  name: 'visual-fx-ui-tree',
  editor: 'fx',
  files: '../../crates/ed-fx/tests/fixtures/tree_project',
  game: 8,
  enables: { EnableFxEditor: true },
})

test('the parts of an effect are changed', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const tree = project.panel(page, 'tree')
  const inspector = project.panel(page, 'inspector')
  const curve = project.panel(page, 'curve')
  const effect = (id: number) => project.row(page, 'effects', `f${String(id).padStart(9, '0')}`)
  const rows = tree.getByRole('treeitem')
  const node = (text: string) => rows.filter({ hasText: text })
  const item = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const dialog = page.getByRole('dialog')
  const select = async (text: string) => {
    await node(text).first().click()
    await expect(node(text).first()).toHaveAttribute('aria-selected', 'true')
  }

  await effect(300).click()
  await expect(node('Root (3): PointSprite')).toBeVisible()
  await expect(node('Levels of Detail (2)')).toBeVisible()
  await project.picture(page, '1-tree')

  // Nodes: a copy, back, hidden, and what the Proxy node starts in its place
  const count = await rows.count()
  await select('Basic Node (1)')
  await page.keyboard.press('Control+d')
  await expect(node('Basic Node (1)')).toHaveCount(2)
  await page.keyboard.press('Control+z')
  await expect(rows).toHaveCount(count)
  await node('Basic Node (1)').getByRole('button', { name: 'Hide' }).click()
  await expect(node('Basic Node (1)').getByRole('button', { name: 'Show' })).toBeVisible()
  await node('Proxy → f000507023').click({ button: 'right' })
  await project.picture(page, '2-node-menu')
  await item('Inline Proxy').click()
  await expect(dialog.getByText(/f000507023/)).toBeVisible()
  await project.picture(page, '3-inline')
  await dialog.getByRole('button', { name: 'Inline Proxy' }).click()
  await expect(node('Proxy')).toHaveCount(0)

  // States and what leads out of them
  await select('State 0')
  const first = inspector.getByRole('region').first()
  await expect(first).toBeVisible()
  await first.getByRole('textbox', { name: /Number$/ }).fill('2.5')
  await page.keyboard.press('Tab')
  await expect(inspector.getByText('1. State Time < 2.5 → end')).toBeVisible()
  await inspector.getByRole('button', { name: 'Add Condition' }).click()
  await expect(inspector.getByRole('region')).toHaveCount(3)
  await project.picture(page, '4-state')
  await node('State 0').click({ button: 'right' })
  await item(/^Delete State/).click()
  await expect(dialog.getByText(/start/).first()).toBeVisible()
  await page.keyboard.press('Escape')

  // The values of an action, and a curve
  await effect(301).click()
  await select('NodeMovement: NodeAcceleration')
  await inspector.getByRole('button', { name: 'Speed Z', exact: true }).click()
  await expect(curve.getByText('NodeAcceleration: Speed Z')).toBeVisible()
  await curve.getByRole('textbox', { name: 'Time 1' }).fill('0.25')
  await curve.getByRole('textbox', { name: 'Value 1' }).fill('-2')
  await page.keyboard.press('Tab')
  await expect(curve.getByRole('textbox', { name: 'Time 1' })).toHaveValue('0.25')
  await curve.getByRole('combobox', { name: /^Function/ }).click()
  await page.getByRole('option', { name: 'Bezier' }).click()
  await expect(curve.getByText('Slope out')).toBeVisible()
  const key = curve.locator('circle[data-key="0 1"]')
  const box = (await key.boundingBox())!
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2]
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x - 30, y + 10, { steps: 3 })
  await page.mouse.move(x - 60, y + 30, { steps: 3 })
  await project.picture(page, '5-drag')
  await page.mouse.up()
  const time = curve.getByRole('textbox', { name: 'Time 2' })
  await expect(time).not.toHaveValue('0.756007')
  await expect(async () => expect(Number(await time.inputValue())).toBeLessThan(0.75)).toPass()
  await curve.getByRole('combobox', { name: /^Add Modifier/ }).click()
  await page.getByRole('option', { name: 'RandomRange' }).click()
  await curve.getByRole('textbox', { name: 'Maximum' }).fill('3')
  await page.keyboard.press('Tab')
  await expect(curve.locator('svg polygon')).toHaveCount(1)
  await project.picture(page, '6-curve')

  // A model from the binders
  await select('Appearance: Model')
  await inspector.getByRole('button', { name: 'Browse' }).nth(1).click()
  await project.picture(page, '7-browse')
  await expect(dialog.getByText('1 found')).toBeVisible()
  await dialog.getByRole('button', { name: /^s00007/ }).click()
  await expect(dialog).toHaveCount(0)
  await expect(inspector.getByText('s00007.flver', { exact: true }).first()).toBeVisible()
  await inspector.getByRole('button', { name: /^Options/ }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Show Raw Values' }).click()
  await page.keyboard.press('Escape')
  await expect(inspector.getByText(/^Unk02/)).toBeVisible()
  await project.picture(page, '8-raw')

  const saved = project.path('sfx/sfxbnd_commoneffects.ffxbnd.dcx')
  await page.keyboard.press('Control+s')
  // The values in the made-up effects are rightly refused
  await approveRetry(page, 'sfx/sfxbnd_commoneffects.ffxbnd.dcx')
  await page.keyboard.press('Control+s')
  await expect(() => expect(readFileSync(saved).length).toBeGreaterThan(1000)).toPass({ timeout: 60_000 })
  expect(problems).toEqual([])
})
