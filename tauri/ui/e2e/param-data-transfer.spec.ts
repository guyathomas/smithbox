import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'

// Out to CSV and back in, by the tool, the menus and the dialogs. The files are made by
// crates/ed-param/tests/param_fields.rs
const fixture = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
const guid = '6f0d2c54-1b7e-4b1f-9a55-0c3f7d9e2a10'
let folder: string
let out: string
let address: string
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

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-data-transfer-'))
  out = join(folder, 'out')
  cpSync(fixture, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  mkdirSync(out)
  const project = {
    ProjectGUID: guid,
    ProjectName: 'Prosthetics',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    EnableParamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
  address = await start()
})

test.afterAll(async () => {
  if (program && program.exitCode === null) {
    await new Promise((resolve) => {
      program!.on('exit', resolve)
      program!.kill()
    })
  }
  if (folder) rmSync(folder, { recursive: true, force: true })
})

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-data-transfer`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

/** What the next dialog of the system gives. */
async function pick(page: Page, path: string) {
  const args = [{ kind: 'Paths', paths: [path] }]
  const data = { name: 'test/answer-dialogs', project: null, args }
  expect((await page.request.post(new URL('/api/call', address).href, { data })).ok()).toBe(true)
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

const original = [
  '1000 Kusabimaru',
  '2000 Mortal Blade',
  '2000 Mortal Blade (second)',
  '3000 Shuriken Wheel',
  '3500 New',
]

async function open(page: Page) {
  const problems: string[] = []
  page.setDefaultTimeout(10_000)
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(address)
  await page.getByText('Prosthetics').first().dblclick()
  await page.locator('[data-rail=param]').click({ timeout: 60_000 })
  const params = page.locator('[data-panel="param/params@0"]')
  const list = page.locator('[data-panel="param/rows@0"]').getByRole('listbox', { name: 'Rows' })
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  await expect.poll(() => shown(list)).toEqual(original)
  return {
    problems,
    list,
    tools: page.locator('[data-panel="param/tools"]'),
    dialog: page.getByRole('dialog'),
    row: (text: string) => list.getByRole('option').filter({ hasText: text }),
    /** Goes through the menus of the menu bar. */
    menu: async (...path: string[]) => {
      await page.getByRole('menubar').getByRole('menuitem', { name: path[0], exact: true }).click()
      for (const name of path.slice(1)) await page.getByRole('menuitem', { name, exact: true }).last().click()
    },
  }
}

test('with the tools beside the lists', async ({ page }) => {
  test.setTimeout(180_000)
  const { list, tools, row, problems } = await open(page)
  const box = (name: string) => tools.getByRole('textbox', { name, exact: true })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const choose = async (label: string, option: string) => {
    await tools.getByRole('combobox', { name: label }).click()
    await page.getByRole('option', { name: option, exact: true }).click()
  }

  // Names of the program for this game
  await choose('The tool to show', 'Rows: Row Names')
  await expect(tools.getByRole('combobox', { name: 'Language: English' })).toBeVisible()
  await picture(page, '1-names-import')
  await tools.getByRole('tab', { name: 'Edit' }).click()
  await row('Kusabimaru').click()
  await row('Mortal Blade')
    .first()
    .click({ modifiers: ['Control'] })
  await expect(tools.getByText('2 rows selected.')).toBeVisible()
  await box('Text to Add').fill('Old ')
  await button('Add Text to Start of Row Name').click()
  const renamed = ['1000 Old Kusabimaru', '2000 Old Mortal Blade', ...original.slice(2)]
  await expect.poll(() => shown(list)).toEqual(renamed)
  await picture(page, '2-names-edit')
  await tools.getByRole('tab', { name: 'Replace' }).click()
  await box('Target Strings 1').fill('Old')
  await box('Replacement String').fill('New')
  await button('Replace').click()
  await expect.poll(async () => (await shown(list))[0]).toBe('1000 New Kusabimaru')
  await row('New Kusabimaru').click()
  await page.keyboard.press('Control+z')
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)

  // Export some fields, change the text and import it
  await choose('The tool to show', 'Data: Data Transfer')
  await tools.getByRole('tab', { name: 'Export' }).click()
  await button('Clear All').click()
  await tools.getByRole('checkbox', { name: 'Row Name' }).click()
  await tools.getByRole('checkbox', { name: /behaviorVariationId/ }).click()
  await button('Export to Window').click()
  const output = box('Export Output')
  await expect(output).toHaveValue(/^ID,Name,behaviorVariationId\r?\n1000,Kusabimaru,0/)
  await expect(output).toBeInViewport()
  await expect(tools.getByText('EquipParamWeapon: 5 rows')).toBeVisible()
  await picture(page, '3-export')
  const csv = (await output.inputValue()).replace('Kusabimaru,0', '"Kusabimaru, mended",7')
  await tools.getByRole('tab', { name: 'Import' }).click()
  await box('CSV Input').fill(csv)
  await button('Import').click()
  await expect.poll(async () => (await shown(list))[0]).toBe('1000 Kusabimaru, mended')
  await expect(tools.getByText(/2 cells/)).toBeInViewport()
  await picture(page, '4-import')
  await box('CSV Input').fill('Name\n1')
  await button('Import').click()
  await expect(tools.getByRole('alert')).toBeVisible()
  await row('3000').click()
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)

  // Every param to a folder, and back with a file that is for none
  await tools.getByRole('tab', { name: 'Export' }).click()
  await choose('Export Mode', 'File')
  await choose('Export Type', 'All Params')
  await pick(page, out)
  await button('Set Export Directory').click()
  await expect(box('Export Directory')).toHaveValue(out)
  await button('Export to File').click()
  await expect(tools.getByText(/Wrote \d+ files to/)).toBeVisible()
  await picture(page, '5-export-files')
  const file = join(out, 'EquipParamWeapon.csv')
  writeFileSync(file, readFileSync(file, 'utf8').replace('Shuriken Wheel', 'Wheel'))
  writeFileSync(join(out, 'Unknown.csv'), 'ID,Name\n1,a\n')
  await tools.getByRole('tab', { name: 'Import' }).click()
  await choose('Import Mode', 'All Params')
  await box('Import Directory').fill(out)
  await button('Import from Source Folder').click()
  await expect(tools.getByText('This project has no param for Unknown.csv.')).toBeVisible()
  await expect(row('3000 Wheel')).toBeVisible()
  await picture(page, '6-import-files')
  await row('3000').click()
  await page.keyboard.press('Control+z')
  await expect.poll(() => shown(list)).toEqual(original)
  expect(problems).toEqual([])
})

test('with the menus and the dialogs', async ({ page }) => {
  test.setTimeout(180_000)
  const { list, dialog, row, menu, problems } = await open(page)

  // The names, out and in again
  await menu('Tools', 'Data Transfer', 'Export CSV', 'Quick Actions')
  await picture(page, '7-menu')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await menu(
    'Tools',
    'Data Transfer',
    'Export CSV',
    'All Rows',
    'Export to Window',
    'Export Specific Field',
    'Row Name',
  )
  const output = dialog.getByRole('textbox', { name: 'Export Output' })
  await expect(output).toHaveValue(/^ID,Name\r?\n1000,Kusabimaru/)
  await dialog.getByRole('textbox', { name: 'Delimiter' }).fill(';')
  await page.keyboard.press('Tab')
  await expect(output).toHaveValue(/^ID;Name\r?\n1000;Kusabimaru/)
  await picture(page, '8-export-dialog')
  await dialog.getByRole('button', { name: 'Close' }).last().click()
  await expect(dialog).toHaveCount(0)

  await menu('Tools', 'Data Transfer', 'Import CSV', 'Row Name')
  await dialog.getByRole('textbox', { name: 'CSV Input' }).fill('ID;Name\n1000;Sabimaru\n9999;Nobody')
  await dialog.getByRole('button', { name: 'Import', exact: true }).click()
  await expect(dialog.getByRole('alert')).toBeVisible()
  await picture(page, '9-import-dialog')
  await dialog.getByRole('checkbox', { name: 'Ignore Missing Rows' }).click()
  await dialog.getByRole('button', { name: 'Import', exact: true }).click()
  await expect(dialog.getByRole('status')).toBeVisible()
  await dialog.getByRole('button', { name: 'Close' }).last().click()
  await expect.poll(async () => (await shown(list))[0]).toBe('1000 Sabimaru')

  // A file, for the selected rows
  const files = join(out, 'by menu')
  mkdirSync(files)
  await row('3000').click()
  await pick(page, files)
  await menu('Tools', 'Data Transfer', 'Export CSV', 'Selected Rows', 'Export to File', 'Export All Fields')
  const file = join(files, 'EquipParamWeapon.csv')
  await expect.poll(() => existsSync(file)).toBe(true)
  expect(readFileSync(file, 'utf8').split('\n').filter(Boolean)).toHaveLength(2)
  writeFileSync(file, readFileSync(file, 'utf8').replace('Shuriken Wheel', 'Wheel'))
  await pick(page, file)
  await menu('Tools', 'Data Transfer', 'Import CSV', 'From File', 'All Fields')
  await expect(row('3000 Wheel')).toBeVisible()
  // What came of it is in the log
  await expect(page.getByText('Failed')).toHaveCount(0)

  // The names of rows, by their menu
  await row('Mortal Blade (second)').click()
  await row('3000').click({ modifiers: ['Control'] })
  await row('3000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Name Manipulation' }).click()
  await page.getByRole('menuitem', { name: 'Adjust' }).click()
  await picture(page, '10-row-menu')
  await page.getByRole('menuitem', { name: 'Postpend Text to Name' }).click()
  await dialog.getByRole('textbox', { name: 'Text to Add' }).fill(' +1')
  await picture(page, '11-names-dialog')
  await dialog.getByRole('button', { name: 'Add Text to End of Row Name' }).click()
  await expect(dialog).toHaveCount(0)
  const changed = ['1000 Sabimaru', '2000 Mortal Blade', '2000 Mortal Blade (second) +1', '3000 Wheel +1', '3500 New']
  await expect.poll(() => shown(list)).toEqual(changed)

  // To files that C# reads, and back
  await pick(page, files)
  await menu('Tools', 'Row Names', 'Export', 'JSON', 'Selected Param')
  const names = join(files, 'Row Name Export')
  await expect.poll(() => existsSync(names)).toBe(true)
  await expect.poll(() => readdirSync(names)).toEqual(['EquipParamWeapon.json'])
  await row('3000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Name Manipulation' }).click()
  await page.getByRole('menuitem', { name: 'Adjust' }).click()
  await page.getByRole('menuitem', { name: 'Clear Text from Name' }).click()
  await expect.poll(async () => (await shown(list))[3]).toBe('3000')
  await pick(page, names)
  await menu('Tools', 'Row Names', 'Import', 'From JSON File', 'Selected Param')
  await expect.poll(() => shown(list)).toEqual(changed)
  expect(problems).toEqual([])
})
