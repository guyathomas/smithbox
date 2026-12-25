import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// A program of its own: the others have no project with files. The files are made by crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-ui-fields-'))
  cpSync(files, folder, { recursive: true })
  // Icons that a number of a row shows
  const sheets = join(import.meta.dirname, '../../crates/ed-texture/tests/fixtures/ui_project/project/menu/hi')
  cpSync(sheets, join(folder, 'project/menu/hi'), { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const project = {
    ProjectGUID: '6b1f7f0e-3f43-4b43-9d3a-0c1f5a3f2a11',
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

async function call(page: Page, name: string, args: unknown, project: number | null = null) {
  const answer = await page.request.post(`${url}/api/call`, { data: { name, project, args } })
  expect(answer.ok(), `${name}: ${await answer.text()}`).toBe(true)
  return answer.json()
}

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-ui-fields`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

test('the fields of a row', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  const hint = page.getByText('Select a row to see its properties.')
  await expect(hint).toBeVisible({ timeout: 30_000 })
  await picture(page, '0-nothing')

  const { selected } = await call(page, 'project/list', null)
  const select = (param: string, row: number) =>
    call(page, 'project/navigate', `param/select/0/${param}/${row}`, selected)
  await select('EquipParamWeapon', 1000)
  const fields = page.locator('[data-panel="param/fields@0"]')
  const row = (path: string) => fields.locator(`[data-path="${path}"]`).last()
  const field = (path: string) => row(path).getByRole('textbox')
  await expect(field('iconId')).toHaveValue('0')
  await expect(field('Name')).toHaveValue('Kusabimaru')
  await picture(page, '1-row')

  const icon = row('iconId').getByRole('img')
  await expect(icon).toHaveCount(0)
  await field('iconId').fill('2')
  await field('iconId').press('Tab')
  await expect(icon).toHaveAccessibleName(/MENU_ItemIcon_00002/)
  await picture(page, '1-icon')

  // Left by Tab, then by Escape
  await field('iconId').fill('35')
  await field('iconId').press('Tab')
  await expect(row('iconId').locator('[data-column="0"]')).toHaveAttribute('data-mark', /modified/)
  await expect(icon).toHaveCount(0)
  await field('sortId').fill('5')
  await field('sortId').press('Escape')
  await expect(field('sortId')).toHaveValue('0')

  // Refused, and what was typed stays
  await field('Name').fill('Loaded Shuriken')
  await field('ID').fill('many')
  await field('ID').press('Enter')
  await expect(row('ID').getByRole('alert')).toBeVisible()
  await expect(field('Name')).toHaveValue('Loaded Shuriken')
  await picture(page, '2-refused')
  await field('ID').press('Escape')

  await page.keyboard.press('Control+z')
  await expect(field('Name')).toHaveValue('Kusabimaru')

  // Pins, and the search
  await row('iconId').getByRole('rowheader').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Pinning' }).click()
  await picture(page, '3-menu')
  await page.getByRole('menuitem', { name: /^Pin\s*$/ }).click()
  await expect(fields.locator('[data-path="iconId"]')).toHaveCount(2)
  const search = fields.getByRole('search').getByRole('textbox')
  await search.fill('modified')
  await expect(fields.getByRole('status')).toHaveText('3 / 270 fields')
  await picture(page, '4-search')
  await search.fill('(')
  await expect(fields.getByRole('search').getByRole('alert')).toContainText('Search not applied')
  await picture(page, '5-wrong-search')
  await search.press('Escape')

  await select('ItemLotParam', 10)
  await expect(fields.getByText('% chance').first()).toBeVisible()
  await picture(page, '6-groups')
  await fields.getByRole('button', { name: 'Options' }).click()
  await page.getByRole('menuitem', { name: 'Presentation' }).click()
  await picture(page, '7-options')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await call(page, 'settings/set', { values: { ParamEditor_Field_List_Field_Layout_Display_Type: 0 } })
  await expect(fields.getByRole('button', { expanded: true }).first()).toBeVisible()
  await fields.getByRole('button', { expanded: true }).first().click()
  await expect(fields.getByRole('button', { expanded: false }).last()).toBeVisible()
  await picture(page, '8-closed')
  expect(problems).toEqual([])
})
