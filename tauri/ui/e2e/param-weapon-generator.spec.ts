import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'

// A program of its own, with a project of Sekiro whose files are made by crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-weapon-generator-'))
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const guid = '5d2c1f8a-0b7e-4e0c-9d39-61b1b7b90a05'
  const project = {
    ProjectGUID: guid,
    ProjectName: 'Prosthetics',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    AutoSelect: true,
    EnableParamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
  const args = ['run', '--locked', '-p', 'headless', '--', '--port', '0', '--ui', 'dist-e2e', '--demo', '--data']
  program = spawn('cargo', [...args, join(folder, 'data')], { stdio: ['ignore', 'pipe', 'inherit'] })
  url = await new Promise((resolve, reject) => {
    program.on('exit', (code) => reject(new Error(`headless ended with ${code}`)))
    program.stdout!.on('data', (data: Buffer) => {
      const found = /http:\/\/\S+/.exec(String(data))
      if (found) resolve(found[0])
    })
  })
})

test.afterAll(() => {
  program?.kill()
  if (folder) rmSync(folder, { recursive: true, force: true })
})

test('an infusion of the selected weapons, and its undo', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  await page.getByRole('option', { name: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  const rows = page.locator('[data-panel="param/rows@0"]')
  const tools = page.locator('[data-panel^="param/tools"]')
  await page.getByRole('combobox', { name: 'The tool to show' }).click()
  await page.getByRole('option', { name: 'Rows: Weapon Generator', exact: true }).click()

  await expect(tools.getByText('No infusions.')).toBeVisible()
  const block = tools.getByRole('textbox', { name: 'ID Block' })
  await block.fill('1000')
  await block.press('Enter')
  await tools.getByRole('button', { name: 'Add Infusion' }).click()
  await tools.getByRole('button', { name: 'New Infusion (+100) - 0 rules' }).click()
  const infusion = tools.getByRole('group', { name: 'New Infusion' })
  await infusion.getByRole('textbox', { name: 'Name', exact: true }).fill('Heavy')
  // The click leaves the field, which applies it
  await infusion.getByRole('button', { name: 'Add Rule' }).click()
  const rule = tools.getByRole('group', { name: '<field>' })
  await rule.getByRole('combobox', { name: /^Field:/ }).click()
  await page.getByRole('option', { name: /^weight\b/ }).click()
  const value = tools.getByRole('group', { name: 'weight', exact: true }).getByRole('textbox', { name: 'Value' })
  await value.fill('7')
  await value.press('Enter')

  await rows.getByRole('option', { name: 'Kusabimaru' }).click()
  await rows.getByRole('option', { name: 'Shuriken Wheel' }).click({ modifiers: ['ControlOrMeta'] })
  await expect(tools.getByText('2 new rows for 2 base weapons and 1 infusions.')).toBeVisible()
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, 'weapon-generator.png') })
  await tools.getByRole('button', { name: 'Generate', exact: true }).click()
  await expect(tools.getByText('Added 2 rows and overwrote 0, for 2 base weapons.')).toBeVisible()
  // The names come from the pattern of a new infusion
  await expect(rows.getByRole('option', { name: /1100.*Kusabimaru/ })).toHaveAttribute('aria-selected', 'true')
  await expect(rows.getByRole('option', { name: /3100.*Shuriken Wheel/ })).toBeVisible()

  await page.keyboard.press('Control+z')
  await expect(rows.getByRole('option', { name: /1100|3100/ })).toHaveCount(0)
  await expect(tools.getByText('2 new rows for 2 base weapons and 1 infusions.')).toBeVisible()

  const file = join(folder, 'project/.smithbox/Workflow/Weapon Generator/Weapon Generator.json')
  expect(existsSync(file)).toBe(true)
  expect(JSON.parse(readFileSync(file, 'utf8'))).toMatchObject({ IdBlock: 1000, Infusions: [{ Name: 'Heavy' }] })
  expect(problems).toEqual([])
})
