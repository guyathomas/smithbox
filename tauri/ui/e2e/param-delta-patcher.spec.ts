import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// From an edit to a patch and back. A program of its own: the others have no project with files. The files are made by
// crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
let folder: string
let patches: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-delta-patcher-'))
  patches = join(folder, 'data/Data/Param Deltas')
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const project = {
    ProjectGUID: '0c0a3b52-6d1c-4b4e-8f39-5a3e2f6b7d21',
    ProjectName: 'Prosthetics',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    AutoSelect: true,
    EnableParamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${project.ProjectGUID}.json`), JSON.stringify(project))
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-delta-patcher`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

test('an edit goes out as a patch and comes in again', async ({ page }) => {
  test.setTimeout(120_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  const tool = page.locator('[data-panel^="param/tools"]')
  // Other tools may be there too
  const choice = tool.getByRole('combobox', { name: 'The tool to show' })
  const empty = tool.getByText('There are no patches yet')
  await expect(choice.or(empty).first()).toBeVisible({ timeout: 30_000 })
  if (await choice.count()) {
    await choice.click()
    await page.getByRole('option', { name: 'Patches' }).click()
  }
  await expect(empty).toBeVisible()
  await picture(page, '1-empty')

  const params = page.locator('[data-panel="param/params@0"]')
  const rows = page.locator('[data-panel="param/rows@0"]')
  const fields = page.locator('[data-panel="param/fields@0"]')
  const icon = fields.locator('[data-path="iconId"]').last().getByRole('textbox')
  await params.getByRole('option').filter({ hasText: 'EquipParamWeapon' }).click()
  await rows.getByRole('option').filter({ hasText: 'Kusabimaru' }).click()
  await icon.fill('35')
  await icon.press('Tab')

  // Out
  await tool.getByRole('tab', { name: 'Export' }).click()
  await tool.getByRole('button', { name: 'Export Delta' }).click()
  await expect(tool.getByText("The file name can't be empty.")).toBeVisible()
  await expect(tool.getByText('Selected now: EquipParamWeapon, rows: 1')).toBeVisible()
  await tool.getByRole('textbox', { name: 'Filename' }).fill('Longer sword')
  await tool.getByRole('textbox', { name: 'Tags' }).fill('Weapons')
  await tool.getByRole('combobox', { name: 'Param Selection Type' }).click()
  await page.getByRole('option', { name: 'All', exact: true }).click()
  await tool.getByRole('combobox', { name: 'Row Selection Type' }).click()
  await page.getByRole('option', { name: 'Modified' }).click()
  await picture(page, '2-export')
  await tool.getByRole('button', { name: 'Export Delta' }).click()
  const dialog = page.getByRole('dialog')
  const weapons = dialog.getByRole('treeitem').filter({ hasText: 'EquipParamWeapon' })
  await weapons.getByText('EquipParamWeapon').dblclick()
  const sword = dialog.getByRole('treeitem').filter({ hasText: 'Kusabimaru' })
  await sword.getByText('Kusabimaru').dblclick()
  await expect(dialog.getByText('iconId: 35')).toBeVisible()

  // Only this field
  await dialog.getByRole('button', { name: 'Disable All' }).click()
  await expect(dialog.getByRole('button', { name: 'Export', exact: true })).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('checkbox', { name: 'iconId: 35' }).click()
  await expect(weapons.getByText('(Mixed)')).toBeVisible()
  await picture(page, '3-preview')
  await dialog.getByRole('button', { name: 'Export', exact: true }).click()
  await expect(tool.getByText('Saved param delta: Longer sword.json')).toBeVisible()
  const patch = JSON.parse(readFileSync(join(patches, 'Longer sword.json'), 'utf8'))
  expect(patch).toMatchObject({ ProjectType: 7, Tag: 'Weapons' })
  expect(patch.Params).toHaveLength(1)
  expect(patch.Params[0].Rows[0].Fields).toEqual([{ Field: 'iconId', Value: '35' }])
  await icon.focus()
  await icon.press('Escape')
  await page.keyboard.press('Control+z')
  await expect(icon).toHaveValue('0')

  // In
  await tool.getByRole('tab', { name: 'Import' }).click()
  const entry = tool.getByRole('option').filter({ hasText: 'Longer sword' })
  await entry.click()
  await expect(tool.getByRole('option').filter({ hasText: 'Weapons' })).toBeVisible()
  await picture(page, '4-import')
  await tool.getByRole('button', { name: 'Import Delta' }).click()
  await expect(dialog.getByText('Params Changed: 1')).toBeVisible()
  await dialog.getByRole('button', { name: 'Import', exact: true }).click()
  await expect(icon).toHaveValue('35')
  await expect(tool.getByRole('status')).toHaveText(
    "Imported 'Longer sword'. Params: 1, rows modified: 1, added: 0, deleted: 0",
  )
  await picture(page, '5-imported')
  await icon.focus()
  await icon.press('Escape')
  await page.keyboard.press('Control+z')
  await expect(icon).toHaveValue('0')

  // Another name, and gone
  await entry.click({ button: 'right' })
  await picture(page, '6-menu')
  await page.getByRole('menuitem', { name: 'Edit...' }).click()
  await dialog.getByRole('textbox', { name: 'Name' }).fill('Sword')
  await dialog.getByRole('textbox', { name: 'Tag' }).fill('')
  await picture(page, '7-edit')
  await dialog.getByRole('button', { name: 'Update' }).click()
  await expect(tool.getByRole('option').filter({ hasText: 'General' })).toBeVisible()
  expect(readdirSync(patches)).toEqual(['Sword.json'])
  await tool.getByRole('option').filter({ hasText: 'Sword' }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Delete...' }).click()
  await dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(tool.getByText('There are no patches yet')).toBeVisible()
  expect(readdirSync(patches)).toEqual([])
  expect(problems).toEqual([])
})
