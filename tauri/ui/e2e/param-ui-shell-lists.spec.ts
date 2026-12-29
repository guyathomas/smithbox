import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { startHeadless } from './headless'

// The path of a user through the Param Editor, from the project to the saved file. A program of its own: the others have
// no project with files. The files are made by crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
const guid = '3d0f6f0a-9f0b-4a54-8f5e-2f9a5c0d7e11'
let folder: string
let server: ReturnType<typeof startHeadless> | undefined

async function start(): Promise<string> {
  server = startHeadless(join(folder, 'data'))
  return server.address
}

async function stop() {
  const old = server
  server = undefined
  await old?.stop()
}

test.beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), 'param-ui-shell-lists-'))
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const project = {
    ProjectGUID: guid,
    ProjectName: 'Prosthetics',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    EnableParamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
})

test.afterAll(async () => {
  await stop()
  if (folder) rmSync(folder, { recursive: true, force: true })
})

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-ui-shell-lists`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

/** The IDs and names of a list on screen. */
const shown = (rows: Locator) =>
  rows.getByRole('option').evaluateAll((all) =>
    all.map((row) =>
      [...row.querySelectorAll('.line > *')]
        .map((cell) => cell.textContent.trim())
        .join(' ')
        .trim(),
    ),
  )

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(await start())

  // Open a project
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  const params = page.locator('[data-panel="param/params@0"]')
  const rows = page.locator('[data-panel="param/rows@0"]')
  const fields = page.locator('[data-panel="param/fields@0"]')
  const list = rows.getByRole('listbox', { name: 'Rows' })
  const row = (text: string) => list.getByRole('option').filter({ hasText: text })
  await expect(rows.getByText('Select a param to see its rows.')).toBeVisible({ timeout: 30_000 })

  // Pick a param
  const paramSearch = params.getByRole('search').getByRole('textbox')
  await paramSearch.fill('weapon')
  await expect(params.getByRole('option').filter({ hasText: 'ItemLotParam' })).toHaveCount(0)
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click()
  await paramSearch.fill('')
  await expect(params.getByRole('option').filter({ hasText: 'ItemLotParam' })).toBeVisible()
  const original = [
    '1000 Kusabimaru',
    '2000 Mortal Blade',
    '2000 Mortal Blade (second)',
    '3000 Shuriken Wheel',
    '3500 New',
  ]
  await expect.poll(() => shown(list)).toEqual(original)
  await picture(page, '1-param')

  // Search
  const search = rows.getByRole('search').getByRole('textbox')
  await search.fill('mortal')
  await expect(rows.getByRole('status')).toHaveText('2 / 5 rows')
  await expect.poll(() => shown(list)).toEqual(original.slice(1, 3))
  await search.fill('id (')
  await expect(rows.getByRole('alert')).toContainText('Search not applied')
  await expect.poll(() => shown(list)).toEqual(original)
  await picture(page, '2-wrong-search')
  await search.fill('')
  await expect(rows.getByRole('alert')).toHaveCount(0)

  // Select one row or several, and edit their fields
  const field = (path: string) => fields.locator(`[data-path="${path}"]`).last().getByRole('textbox')
  await row('Kusabimaru').click()
  await expect(field('Name')).toHaveValue('Kusabimaru')

  // Changing both fields is a single edit. Subsequent rows follow the measured height.
  const dialog = page.getByRole('dialog')
  const longName = 'Kusabimaru with an unusually long name that must wrap within the list column'
  await row('Kusabimaru').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Edit ID and Name' }).click()
  await dialog.getByRole('textbox', { name: 'ID' }).fill('1001')
  await dialog.getByRole('textbox', { name: 'Name' }).fill(longName)
  await dialog.getByRole('button', { name: 'Apply' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(field('ID')).toHaveValue('1001')
  await expect(field('Name')).toHaveValue(longName)
  const layout = () =>
    list.getByRole('option').evaluateAll(([first, next]) => {
      if (!first || !next) return false
      const a = first.getBoundingClientRect()
      const b = next.getBoundingClientRect()
      return a.height > b.height + 1 && Math.abs(b.top - a.bottom) < 1
    })
  await expect.poll(layout).toBe(true)
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)
  await expect.poll(layout).toBe(false)
  await expect(field('ID')).toHaveValue('1000')
  await expect(field('Name')).toHaveValue('Kusabimaru')
  await row('Shuriken Wheel').click({ modifiers: ['Shift'] })
  await expect(list.getByRole('option', { selected: true })).toHaveCount(4)
  await row('Mortal Blade (second)').click({ modifiers: ['ControlOrMeta'] })
  await expect(list.getByRole('option', { selected: true })).toHaveCount(3)
  await field('iconId').fill('77')
  await field('iconId').press('Tab')
  await expect(params.getByRole('option').filter({ hasText: 'EquipParamWeapon*' })).toBeVisible()
  // As in the C# program only the active row is edited, which is the one the range began at
  await row('Shuriken Wheel').click()
  await expect(field('Name')).toHaveValue('Shuriken Wheel')
  await expect(field('iconId')).toHaveValue('0')
  await row('Mortal Blade (second)').click()
  await expect(field('Name')).toHaveValue('Mortal Blade (second)')
  await picture(page, '3-edited')

  // Add
  await rows.getByRole('button', { name: 'Add Row' }).click()
  await expect.poll(() => shown(list)).toEqual([...original.slice(0, 2), '2001', ...original.slice(2)])
  await expect(field('ID')).toHaveValue('2001')
  await row('2001')
    .locator('.line > *')
    .nth(1)
    .click({ modifiers: ['Alt'] })
  await rows.getByRole('textbox', { name: 'Name' }).fill('Added')
  await page.keyboard.press('Enter')
  await expect(row('2001 Added')).toBeVisible()

  // Duplicate. The selection stays, as in the C# program
  await page.keyboard.press('Control+d')
  await expect.poll(async () => (await shown(list)).slice(2, 4)).toEqual(['2001 Added', '2002 Added_1'])
  await expect(field('ID')).toHaveValue('2001')

  // Delete two
  await row('New').click()
  await row('2002').click({ modifiers: ['ControlOrMeta'] })
  await page.keyboard.press('Delete')
  await expect(row('2002')).toHaveCount(0)
  await expect(row('New')).toHaveCount(0)

  // Move, by keyboard and by dragging
  await row('Kusabimaru').click()
  await page.keyboard.press('Alt+ArrowDown')
  await expect.poll(async () => (await shown(list)).slice(0, 2)).toEqual(['2000 Mortal Blade', '1000 Kusabimaru'])
  const from = (await row('Shuriken Wheel').boundingBox())!
  const to = (await row('Kusabimaru').boundingBox())!
  await page.mouse.move(from.x + 90, from.y + from.height / 2)
  await page.mouse.down()
  await page.mouse.move(to.x + 90, to.y + to.height, { steps: 5 })
  await page.mouse.move(to.x + 90, to.y + 3, { steps: 5 })
  await picture(page, '4-dragging')
  await page.mouse.up()
  const moved = [
    '2000 Mortal Blade',
    '3000 Shuriken Wheel',
    '1000 Kusabimaru',
    '2001 Added',
    '2000 Mortal Blade (second)',
  ]
  await expect.poll(() => shown(list)).toEqual(moved)

  // Copy and paste, with the menu of a row and the dialog
  await row('Kusabimaru').click()
  await page.keyboard.press('Control+c')
  await row('Kusabimaru').click({ button: 'right' })
  await picture(page, '5-menu')
  await page.getByRole('menuitem', { name: 'Paste' }).click()
  await dialog.getByRole('textbox', { name: 'Row' }).fill('5000')
  await page.keyboard.press('Tab')
  await expect(dialog.getByRole('textbox', { name: 'Offset' })).toHaveValue('4000')
  await picture(page, '6-paste')
  await dialog.getByRole('button', { name: 'Submit' }).click()
  await expect(dialog).toHaveCount(0)
  await expect.poll(() => shown(list)).toEqual([...moved, '5000 Kusabimaru'])
  await expect(field('ID')).toHaveValue('5000')
  await expect(field('iconId')).toHaveValue('77')

  // Undo and redo
  await list.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(moved)
  await page.keyboard.press('Control+z')
  await expect.poll(async () => (await shown(list)).slice(0, 2)).toEqual(['2000 Mortal Blade', '1000 Kusabimaru'])
  await page.keyboard.press('Control+y')
  await page.keyboard.press('Control+y')
  await expect.poll(() => shown(list)).toEqual([...moved, '5000 Kusabimaru'])
  await picture(page, '7-done')

  // Save
  const file = join(folder, 'project/param/gameparam/gameparam.parambnd.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  await expect(params.getByRole('option').filter({ hasText: 'EquipParamWeapon*' })).toHaveCount(0)
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  expect(existsSync(`${file}.prev`)).toBe(true)
  expect(problems).toEqual([])

  // Another start reads what was written
  await stop()
  await page.goto(await start())
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  await expect.poll(() => shown(list)).toEqual([...moved, '5000 Kusabimaru'])
  await row('5000').click()
  await expect(field('iconId')).toHaveValue('77')
  await row('second').click()
  await expect(field('iconId')).toHaveValue('0')
})

test('a long list, and a second view', async ({ page }) => {
  test.setTimeout(120_000)
  await stop()
  await page.goto(await start())
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  const panel = (name: string, view = 0) => page.locator(`[data-panel="param/${name}@${view}"]`)
  const list = panel('rows').getByRole('listbox', { name: 'Rows' })
  const row = (text: string) => list.getByRole('option').filter({ hasText: text })
  await panel('params').getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  await row('3000').click()

  await row('3000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Duplicate with Options...' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('textbox', { name: 'Offset' }).fill('1')
  await dialog.getByRole('textbox', { name: 'Amount' }).fill('400')
  await page.keyboard.press('Tab')
  await picture(page, '8-duplicate')
  await dialog.getByRole('button', { name: 'Duplicate' }).click()
  const count = panel('rows').getByRole('status').filter({ hasText: /rows$/ })
  await expect(count).toHaveText(/40\d \/ 40\d rows/)
  const duplicated = await count.innerText()

  // A new row is scrolled to, wherever it is
  await expect(list.getByRole('option')).not.toHaveCount(406)
  await panel('rows').getByRole('button', { name: 'Add Row' }).click()
  await expect(row('3401')).toBeInViewport()
  await expect(row('3401')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+g')
  await dialog.getByRole('textbox').fill('77')
  await page.keyboard.press('Enter')
  await expect(dialog.getByText('There is no row with the ID 77.')).toBeVisible()
  await dialog.getByRole('textbox').fill('1000')
  await page.keyboard.press('Enter')
  await expect(dialog).toHaveCount(0)
  await expect(row('1000')).toBeInViewport()
  const activeId = panel('fields').locator('[data-path="ID"]').getByRole('textbox')
  await expect(activeId).toHaveValue('1000')
  await page.keyboard.press('Control+z')
  await expect(count).toHaveText(duplicated)
  await page.keyboard.press('Control+y')
  await expect(row('3401')).toBeInViewport()
  await expect(activeId).toHaveValue('3401')

  // Compared by a field
  await panel('fields').locator('[data-path="iconId"]').getByRole('rowheader').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Comparison' }).click()
  await page.getByRole('menuitem', { name: 'Set Compare Field' }).click()
  await expect(panel('rows').getByText('(iconId)')).toBeVisible()
  await picture(page, '9-compared')

  // Another view has a param and a selection of its own, and the same history
  await page.getByRole('menuitem', { name: 'View' }).click()
  await page.getByRole('menuitem', { name: 'New View' }).click()
  await panel('params', 1).getByRole('option').filter({ hasText: 'ItemLotParam' }).click()
  await panel('rows', 1).getByRole('option').filter({ hasText: 'Pellet' }).click()
  await expect(row('3401')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Delete')
  await expect(panel('rows', 1).getByRole('option')).toHaveCount(0)
  await page.getByRole('menuitem', { name: 'Edit' }).click()
  await page.getByRole('menuitem', { name: 'History' }).click()
  await expect(page.locator('[data-panel^="param/history"]').getByRole('button', { name: 'Delete' })).toBeVisible()
  await picture(page, '10-views')
  await page.keyboard.press('Control+z')
  await expect(panel('rows', 1).getByRole('option').filter({ hasText: 'Pellet' })).toBeVisible()
})

test('keys and dialogs reach the rows that were meant', async ({ page }) => {
  test.setTimeout(120_000)
  await stop()
  cpSync(files, folder, { recursive: true })
  // An answer takes a while, as with a big param
  await page.route('**/*', async (route) => {
    if (/"list\/(refresh|select|window)"/.test(route.request().postData() ?? '')) {
      await new Promise((resolve) => setTimeout(resolve, 40))
    }
    await route.continue()
  })
  await page.goto(await start())
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  const params = page.locator('[data-panel="param/params@0"]')
  const rows = page.locator('[data-panel="param/rows@0"]')
  const list = rows.getByRole('listbox', { name: 'Rows' })
  const row = (text: string) => list.getByRole('option').filter({ hasText: text })
  const selected = () => shown(list).then(() => list.getByRole('option', { selected: true }).allInnerTexts())
  const search = rows.getByRole('search').getByRole('textbox')
  const dialog = page.getByRole('dialog')
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  const original = [
    '1000 Kusabimaru',
    '2000 Mortal Blade',
    '2000 Mortal Blade (second)',
    '3000 Shuriken Wheel',
    '3500 New',
  ]
  await expect.poll(() => shown(list)).toEqual(original)

  // The second of two rows with one ID, reached by keys that don't wait
  await row('Kusabimaru').click()
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Delete')
  await expect.poll(() => shown(list)).toEqual(original.filter((name) => !name.includes('second')))
  await expect(row('3000')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)
  await expect(row('second')).toHaveAttribute('aria-selected', 'true')
  expect(await selected()).toHaveLength(1)

  // All that a search finds, before the list shows it
  await search.fill('id 2000')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Control+a')
  await page.keyboard.press('Delete')
  await expect(rows.getByRole('status').filter({ hasText: /rows$/ })).toHaveText('0 / 3 rows')
  await expect(rows.getByRole('status').filter({ hasText: '1 selected, 1 hidden' })).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original.slice(1, 3))
  await search.fill('')

  // Keys in a field are for its text
  await search.fill('Blade')
  await search.press(process.platform === 'darwin' ? 'Meta+ArrowLeft' : 'Home')
  await search.press('Delete')
  await expect(search).toHaveValue('lade')
  await search.press('Escape')
  await expect.poll(() => shown(list)).toEqual(original)

  // Escape and Cancel
  await row('3000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Edit ID and Name' }).click()
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Wrong')
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)
  await row('3000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Edit ID and Name' }).click()
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Wrong')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Delete')
  await page.keyboard.press('Control+d')
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect.poll(() => shown(list)).toEqual(original)

  // Copied rows only fit their own param
  await row('3000').click()
  await page.keyboard.press('Control+c')
  await params.getByRole('option').filter({ hasText: 'ItemLotParam' }).click()
  await page.keyboard.press('Control+v')
  await expect(dialog.getByRole('button', { name: 'Submit' })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Go to EquipParamWeapon' }).click()
  await expect(dialog.getByRole('button', { name: 'Submit' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Submit' }).click()
  await expect(dialog).toHaveCount(0)
  await expect.poll(() => shown(list)).toEqual([...original.slice(0, 4), '3001 Shuriken Wheel_1', '3500 New'])
  await expect(row('3001')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)

  // A range begins at the row that is active in this param
  await params.getByRole('option').filter({ hasText: 'ItemLotParam' }).click()
  await row('Pellet').click()
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click()
  await expect(row('3000')).toHaveAttribute('aria-selected', 'true')
  await row('second').click({ modifiers: ['Shift'] })
  await expect(list.getByRole('option', { selected: true })).toHaveCount(2)
  await expect(row('second')).toHaveAttribute('aria-selected', 'true')
})
