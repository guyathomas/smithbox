import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'

// Mass edit with and without scripts, in a project of param-ui-shell-lists.spec.ts
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
const guid = 'b1f0c1de-6a57-4a53-8a0c-7f3d3f0e5c42'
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

test.beforeAll(() => {
  folder = mkdtempSync(join(tmpdir(), 'param-ui-mass-edit-'))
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
  if (program && program.exitCode === null) {
    const old = program
    await new Promise((resolve) => {
      old.on('exit', resolve)
      old.kill()
    })
  }
  if (folder) rmSync(folder, { recursive: true, force: true })
})

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-ui-mass-edit`. */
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

test('many rows at once, with a script and without', async ({ page }) => {
  test.setTimeout(150_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(await start())
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  const [params, rows, fields, tool] = ['params', 'rows', 'fields', 'mass-edit'].map((name) =>
    page.locator(`[data-panel="param/${name}@0"]`),
  ) as [Locator, Locator, Locator, Locator]
  const list = rows.getByRole('listbox', { name: 'Rows' })
  const row = (text: string) => list.getByRole('option').filter({ hasText: text })
  const icon = fields.locator('[data-path="iconId"]').last().getByRole('textbox')
  const changed = params.getByRole('option').filter({ hasText: 'EquipParamWeapon*' })
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  const original = [
    '1000 Kusabimaru',
    '2000 Mortal Blade',
    '2000 Mortal Blade (second)',
    '3000 Shuriken Wheel',
    '3500 New',
  ]
  await expect.poll(() => shown(list)).toEqual(original)
  await page.getByRole('menuitem', { name: 'View', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Mass Edit' }).click()

  // Without a script: find, plan, apply
  await tool.getByRole('tab', { name: 'Structured' }).click()
  await tool.getByRole('textbox', { name: 'Row IDs' }).fill('2000-3000')
  await page.keyboard.press('Tab')
  await tool.getByRole('button', { name: 'Find', exact: true }).click()
  await expect(tool.getByText('3 rows found in 1 params.')).toBeVisible()
  const found = tool.getByRole('listbox', { name: 'Rows Found' })
  await expect(found.getByRole('option')).toHaveCount(3)
  await picture(page, 'mass-edit-1-found')
  // A click shows the row, also of two with the same ID
  await found.getByRole('option').nth(1).click()
  await expect(list.getByRole('option', { selected: true })).toHaveText(/Mortal Blade \(second\)/)
  await expect(icon).toHaveValue('0')

  await tool.getByRole('tab', { name: 'Edit', exact: true }).click()
  await tool.getByRole('combobox', { name: 'Pick a field...' }).click()
  await page.keyboard.type('iconId')
  await page.getByRole('option', { name: /iconId/ }).click()
  await tool.getByRole('combobox', { name: 'Change: Set To' }).click()
  await page.getByRole('option', { name: 'Add', exact: true }).click()
  await tool.getByRole('textbox', { name: 'Value' }).fill('5')
  await page.keyboard.press('Tab')
  await expect(tool.getByText('3 fields will change, in 3 rows of 1 params.')).toBeVisible()
  await expect(tool.getByRole('listbox', { name: 'Preview' }).getByRole('option').nth(1)).toContainText('0 -> 5')
  await expect(changed).toHaveCount(0)
  await picture(page, 'mass-edit-2-plan')
  await tool.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(tool.getByText('Changed 3 fields.')).toBeVisible()
  await expect(icon).toHaveValue('5')
  await expect(changed).toHaveCount(1)

  // All of it is one step
  await list.press('Control+z')
  await expect(icon).toHaveValue('0')
  await expect(changed).toHaveCount(0)

  // A script that is only shown, and one that fails after its first command: both change nothing
  await tool.getByRole('tab', { name: 'Command Palette' }).click()
  const input = tool.getByRole('textbox', { name: 'Input' })
  const output = tool.getByRole('region', { name: 'Output' }).getByRole('status')
  const first = 'param EquipParamWeapon: id 2.*: iconId: = 9;'
  await input.fill(first)
  await tool.getByRole('button', { name: 'Preview', exact: true }).click()
  await expect(output).toContainText('Preview only. Nothing was changed:')
  await expect(output).toContainText('EquipParamWeapon: 2 field(s) in 2 row(s)')
  await expect(icon).toHaveValue('0')
  await expect(changed).toHaveCount(0)
  await input.fill(`${first}\nparam EquipParamWeapon: id 3.*: iconId: = many;`)
  await tool.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(output).toContainText('The commands before this one were undone, so no params were changed.')
  await expect(output).toContainText('iconId: = many')
  await expect(icon).toHaveValue('0')
  await expect(changed).toHaveCount(0)
  await picture(page, 'mass-edit-3-failed')

  // The autofill menu of the search for rows
  await rows.getByRole('button', { name: 'Select rows...' }).click()
  const menu = page.getByRole('dialog', { name: 'Select rows...' })
  await picture(page, 'mass-edit-4-autofill')
  await menu.getByRole('textbox', { name: /^name: / }).fill('mortal')
  await menu.getByRole('button', { name: 'name', exact: true }).click()
  await expect(menu).toHaveCount(0)
  await expect(rows.getByRole('search').getByRole('textbox')).toHaveValue('name mortal')
  await expect.poll(() => shown(list)).toEqual(original.slice(1, 3))
  await rows.getByRole('search').getByRole('textbox').fill('')
  await expect.poll(() => shown(list)).toEqual(original)

  // The menu of the rows, with a menu that writes the command
  await row('Kusabimaru').click()
  await row('Shuriken Wheel').click({ modifiers: ['Control'] })
  await row('Shuriken Wheel').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Mass Edit' }).click()
  await picture(page, 'mass-edit-5-menu')
  await page.getByRole('menuitem', { name: 'Command Palette' }).click()
  const popup = page.getByRole('dialog', { name: 'Mass Edit', exact: true })
  const script = popup.getByRole('textbox', { name: 'Input' })
  await expect(script).toHaveValue('selection: ')
  await expect(script).toBeFocused()
  await script.fill('')
  await popup.getByRole('button', { name: 'Add command...' }).click()
  const commands = popup.getByRole('dialog', { name: 'Add command...' })
  await commands.getByRole('button', { name: 'selection', exact: true }).click()
  await commands.getByRole('textbox', { name: /^Default filter\.\.\.: / }).fill('Name')
  await commands.getByRole('button', { name: 'Default filter...' }).click()
  await commands
    .getByRole('textbox', { name: /^replacex: / })
    .first()
    .fill('^(.)')
  await commands
    .getByRole('textbox', { name: /^replacex: / })
    .last()
    .fill('$1;')
  await picture(page, 'mass-edit-6-command')
  await commands.getByRole('button', { name: 'replacex', exact: true }).click()
  await expect(script).toHaveValue('selection: Name: replacex ^(.):"$1\\;";')
  await popup.getByRole('button', { name: 'Execute' }).click()
  await expect(popup.getByRole('status')).toContainText('2')
  await picture(page, 'mass-edit-7-popup')
  const renamed = ['1000 K;usabimaru', ...original.slice(1, 3), '3000 S;huriken Wheel', '3500 New']
  await expect.poll(() => shown(list)).toEqual(renamed)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(popup).toHaveCount(0)
  await list.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)
  await expect(changed).toHaveCount(0)
  expect(problems).toEqual([])
})
