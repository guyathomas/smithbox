import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'

// The table groups, in a project of param-ui-shell-lists.spec.ts that makes the weapons a table param
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
const guid = '6c1b9a52-0c53-4a0e-9d39-0f0c5d4a7b21'
let folder: string
let program: ChildProcess | undefined

async function start(): Promise<string> {
  const args = ['run', '--locked', '-p', 'headless', '--', '--port', '0', '--ui', 'dist-e2e', '--demo', '--data']
  const started = spawn('cargo', [...args, join(folder, 'data')], { stdio: ['ignore', 'pipe', 'inherit'] })
  program = started
  return new Promise((resolve, reject) => {
    started.on('exit', (code) => reject(new Error(`headless ended with ${code}`)))
    started.stdout.on('data', (data: Buffer) => {
      const found = /http:\/\/\S+/.exec(String(data))
      if (found) resolve(found[0])
    })
  })
}

async function stop() {
  const old = program
  program = undefined
  if (!old || old.exitCode !== null) return
  await new Promise((resolve) => {
    old.on('exit', resolve)
    old.kill()
  })
}

test.beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), 'param-ui-tables-'))
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  mkdirSync(join(folder, 'project/.smithbox/Project'), { recursive: true })
  writeFileSync(join(folder, 'project/.smithbox/Project/Table Params.json'), '{ "Params": ["EquipParamWeapon"] }')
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-ui-tables`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

/** The cells of a list on screen. */
const shown = (list: Locator) =>
  list.getByRole('option').evaluateAll((all) =>
    all.map((row) =>
      [...row.querySelectorAll('.line > *')]
        .map((cell) => cell.textContent.trim())
        .join(' ')
        .trim(),
    ),
  )

test('the groups of a table param', async ({ page }) => {
  test.setTimeout(150_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const open = async () => {
    await page.goto(await start())
    await page.getByText('Prosthetics').first().dblclick()
    await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  }
  await open()
  const [params, tables, rows] = ['params', 'tables', 'rows'].map((name) =>
    page.locator(`[data-panel="param/${name}@0"]`),
  ) as [Locator, Locator, Locator]
  const groups = tables.getByRole('listbox', { name: 'Table List' })
  const group = (text: string) => groups.getByRole('option').filter({ hasText: text })
  const list = rows.getByRole('listbox', { name: 'Rows' })
  const row = (text: string) => list.getByRole('option').filter({ hasText: text })
  const dialog = page.getByRole('dialog')

  // They are between the params and the rows
  await expect(tables.getByText('Select a param with table groups')).toBeVisible({ timeout: 30_000 })
  const at = async (panel: Locator) => (await panel.boundingBox())!.x
  expect(await at(params)).toBeLessThan(await at(tables))
  expect(await at(tables)).toBeLessThan(await at(rows))

  // A param without groups has all its rows
  await params.getByRole('option').filter({ hasText: 'ItemLotParam' }).click()
  await expect(tables.getByText('ItemLotParam has no table groups.')).toBeVisible()
  await expect(row('Pellet')).toBeVisible()

  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click()
  const original = ['1000 Kusabimaru 1', '2000 Mortal Blade 2', '3000 Shuriken Wheel 1', '3500 New 1']
  await expect.poll(() => shown(groups)).toEqual(original)
  await expect(rows.getByText('Select a table group')).toBeVisible()
  await expect(list.getByRole('option')).toHaveCount(0)
  await picture(page, 'tables-1-groups')

  // By a click and by keys, the rows follow
  await group('2000').click()
  await expect.poll(() => shown(list)).toEqual(['2000 Mortal Blade', '2000 Mortal Blade (second)'])
  await page.keyboard.press('ArrowDown')
  await expect.poll(() => shown(list)).toEqual(['3000 Shuriken Wheel'])
  await page.keyboard.press('Home')
  await expect.poll(() => shown(list)).toEqual(['1000 Kusabimaru'])

  // Keys for the rows work here too
  await group('2000').click()
  await page.keyboard.press('Control+a')
  await expect(list.getByRole('option', { selected: true })).toHaveCount(2)
  await page.keyboard.press('Control+c')
  await page.keyboard.press('Control+v')
  await expect(dialog).toContainText('EquipParamWeapon')
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)

  // A name in the list. It begins with that of the first row
  await group('2000')
    .getByText('Mortal Blade')
    .click({ modifiers: ['Alt'] })
  const name = groups.getByRole('textbox', { name: 'Name' })
  await expect(name).toHaveValue('Mortal Blade')
  await name.fill('Swords')
  await page.keyboard.press('Enter')
  await expect(group('Swords')).toBeVisible()
  // The param itself stays as it was
  await expect(params.getByRole('option').filter({ hasText: 'EquipParamWeapon*' })).toHaveCount(0)

  // The ID, and the name goes with it
  await group('Swords').click({ button: 'right' })
  await picture(page, 'tables-2-menu')
  await page.getByRole('menuitem', { name: 'Edit ID and Name' }).click()
  await dialog.getByRole('textbox', { name: 'ID' }).fill('3000')
  await page.keyboard.press('Tab')
  await expect(dialog.getByRole('alert')).toContainText('Already used. The next free ID is 3001.')
  await picture(page, 'tables-3-edit')
  await dialog.getByRole('textbox', { name: 'ID' }).fill('2500')
  await page.keyboard.press('Tab')
  await dialog.getByRole('button', { name: 'Apply' }).click()
  await expect(dialog).toHaveCount(0)
  const renamed = [original[0], '2500 Swords 2', ...original.slice(2)]
  await expect.poll(() => shown(groups)).toEqual(renamed)
  await expect.poll(() => shown(list)).toEqual(['2500 Mortal Blade', '2500 Mortal Blade (second)'])

  // Within the group
  await row('second').click()
  await page.keyboard.press('Control+d')
  await expect.poll(() => shown(list)).toHaveLength(3)
  await expect(group('2500 Swords')).toContainText('3')
  await page.keyboard.press('Delete')
  await expect.poll(() => shown(list)).toHaveLength(2)
  await expect(row('second')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+z')
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(groups)).toEqual(renamed)

  // Whole groups, by keys while their list has the focus
  await group('3500').click()
  await page.keyboard.press('Control+d')
  await expect.poll(() => shown(groups)).toEqual([...renamed, '3501 New 1'])
  await expect(group('3501')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Delete')
  await expect.poll(() => shown(groups)).toEqual(renamed)
  await expect(rows.getByText('Select a table group')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(group('3501')).toHaveAttribute('aria-selected', 'true')
  await expect.poll(() => shown(list)).toEqual(['3501 New'])

  await group('2500').click()
  await group('2500').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Duplicate with Options...' }).click()
  await dialog.getByRole('textbox', { name: 'Offset' }).fill('500')
  await picture(page, 'tables-4-duplicate')
  await dialog.getByRole('button', { name: 'Duplicate' }).click()
  await expect(dialog).toContainText('ID 3000 is already used by a table group. An offset of 501 would be free.')
  await dialog.getByRole('button', { name: 'Cancel' }).click()

  await tables.getByRole('button', { name: 'New Group' }).click()
  await expect(dialog.getByRole('textbox', { name: 'ID' })).toHaveValue('2501')
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(group('2501')).toHaveAttribute('aria-selected', 'true')
  await expect.poll(() => shown(list)).toEqual(['2501'])

  // Searches
  const search = tables.getByRole('search').getByRole('textbox')
  await search.fill('swo')
  await expect(tables.getByRole('status')).toHaveText('1 / 6 groups')
  await tables.getByRole('button', { name: 'Rows (row search syntax)' }).click()
  await search.fill('name second')
  await expect.poll(() => shown(groups)).toEqual(['2500 Swords 1 / 2'])
  await picture(page, 'tables-5-search')
  await search.fill('id (')
  await expect(tables.getByRole('alert')).toContainText('Search not applied')
  await search.fill('')
  await expect(groups.getByRole('option')).toHaveCount(6)

  // Keys that follow a search at once are for what it finds
  const all = await shown(groups)
  await group('1000').click()
  await search.click()
  await page.keyboard.type('id 3500')
  for (const key of ['Enter', 'ArrowDown', 'Delete']) await page.keyboard.press(key)
  await expect(tables.getByRole('status')).toHaveText('0 / 5 groups')
  await search.fill('')
  await expect.poll(() => shown(groups)).toEqual(all.filter((text) => !text.startsWith('3500')))
  await groups.focus()
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(groups)).toEqual(all)

  // Saved with the params, in a file of its own
  const saved = join(folder, 'project/.smithbox/Project/Param Table Names/English/EquipParamWeapon.json')
  expect(existsSync(saved)).toBe(false)
  await page.keyboard.press('Control+s')
  await expect(params.getByRole('option').filter({ hasText: 'EquipParamWeapon*' })).toHaveCount(0)
  await expect.poll(() => existsSync(saved)).toBe(true)
  expect(JSON.parse(readFileSync(saved, 'utf8'))).toEqual({
    Param: 'EquipParamWeapon',
    Entries: [{ ID: 2500, Name: 'Swords' }],
  })
  expect(problems).toEqual([])

  await stop()
  await open()
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  await expect(group('2500 Swords')).toBeVisible()
  await expect(groups.getByRole('option')).toHaveCount(6)

  // Without them the param is as any other
  await tables.getByRole('button', { name: 'Display Table Section' }).click()
  await expect(list.getByRole('option')).toHaveCount(7)
  await tables.getByRole('button', { name: 'Display Table Section' }).click()
  await expect(groups.getByRole('option')).toHaveCount(6)
})

test('a name that is not saved is asked about', async ({ page }) => {
  test.setTimeout(60_000)
  await stop()
  // The settings of the test before are written once a second, so its last ones can be missing
  rmSync(join(folder, 'data/Configuration'), { recursive: true, force: true })
  await page.goto(await start())
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  await page
    .locator('[data-panel="param/params@0"]')
    .getByRole('option')
    .filter({ hasText: 'EquipParamWeapon' })
    .click({ timeout: 30_000 })
  const groups = page.locator('[data-panel="param/tables@0"]').getByRole('listbox')
  await groups
    .getByRole('option')
    .filter({ hasText: '1000' })
    .getByText('Kusabimaru')
    .click({ modifiers: ['Alt'] })
  await groups.getByRole('textbox').fill('Katana')
  await page.keyboard.press('Enter')
  await expect(groups.getByText('Katana')).toBeVisible()
  await page.getByRole('button', { name: 'Prosthetics' }).click()
  await page.getByRole('menuitem', { name: 'Unload Project' }).click()
  const prompt = page.getByRole('dialog')
  await expect(prompt).toContainText('Param Table Names/English/EquipParamWeapon.json')
  await picture(page, 'tables-6-prompt')
  await prompt.getByRole('button', { name: 'Save All' }).click()
  await expect(prompt).toHaveCount(0)
  const saved = join(folder, 'project/.smithbox/Project/Param Table Names/English/EquipParamWeapon.json')
  expect(readFileSync(saved, 'utf8')).toContain('"Name": "Katana"')
})
