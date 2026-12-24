import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// The path of a user through the GPARAM Editor, from the project to the saved file. A program of its own: the others have no
// project with files. The files are made by crates/ed-gparam/tests/ui.rs
const files = join(import.meta.dirname, '../../crates/ed-gparam/tests/fixtures/ui_project')
const guid = '5b1f3f52-7c0c-4f0e-9d0b-6c1f9f1f2a77'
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
  folder = mkdtempSync(join(tmpdir(), 'script-gparam-ui-'))
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const project = {
    ProjectGUID: guid,
    ProjectName: 'Weather',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    EnableGparamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
})

test.afterAll(async () => {
  const old = program
  if (old && old.exitCode === null) {
    await new Promise((resolve) => {
      old.on('exit', resolve)
      old.kill()
    })
  }
  if (folder) rmSync(folder, { recursive: true, force: true })
})

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test script-gparam-ui`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `gparam-${name}.png`) })
}

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(await start())
  await page.getByText('Weather').first().dblclick()
  await page.locator('[data-rail=gparam]').click({ timeout: 60_000 })
  const panel = (name: string) => page.locator(`[data-panel="gparam/${name}@0"]`)
  const row = (list: string, text: string) => panel(list).getByRole('option').filter({ hasText: text })
  await expect(panel('groups').getByText('Choose a file to see its groups.')).toBeVisible({ timeout: 30_000 })

  // Down to the values
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|9999')
  await expect(panel('files').getByRole('option')).toHaveCount(2)
  await row('files', 'm11_00_0000').click()
  await row('groups', 'Sea Waves').click()
  await row('fields', 'depth').click()
  const values = panel('values').getByRole('option')
  await expect(values).toHaveCount(3)
  const field = (at: number, column: number) => values.nth(at).getByRole('textbox').nth(column)
  await expect(field(1, 1)).toHaveValue('6.5')
  await expect(field(0, 2)).toHaveValue('9')
  await picture(page, '1-values')

  // Edit
  await field(0, 2).fill('42')
  await page.keyboard.press('Enter')
  await expect(row('files', 'm11_00_0000*')).toBeVisible()
  await field(1, 0).fill('x')
  await page.keyboard.press('Enter')
  await expect(values.nth(1).getByRole('alert')).toBeVisible()
  await picture(page, '2-refused')
  await page.keyboard.press('Escape')

  // Duplicate and delete
  await values.nth(2).getByText('Row 2').click()
  await page.keyboard.press('Control+d')
  await expect(values).toHaveCount(4)
  await expect(field(3, 0)).toHaveValue('11')
  await page.keyboard.press('Delete')
  await expect(values).toHaveCount(3)
  await page.keyboard.press('Control+z')
  await expect(values).toHaveCount(4)

  // Colours
  await row('groups', 'colors').click()
  await expect(panel('values').getByText('Choose a field to see its values.')).toBeVisible()
  await row('fields', 'floats').click()
  await expect(field(0, 2)).toHaveValue('128')
  await field(0, 3).fill('51')
  await page.keyboard.press('Enter')
  await expect(field(0, 3)).toHaveValue('51')
  await picture(page, '3-colours')

  // A missing group
  await panel('groups').getByRole('button', { name: 'Groups to Add' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('checkbox').nth(1).click()
  await picture(page, '4-add')
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(panel('groups').getByRole('option')).toHaveCount(4)

  // Copy the file with what is unsaved, and delete the copy
  await row('files', 'm11_00_0000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Copy As' }).click()
  await dialog.getByRole('textbox').fill('m11_00_7777')
  await dialog.getByRole('button', { name: 'Copy As' }).click()
  await expect(dialog).toHaveCount(0)
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|7777')
  await expect(row('files', 'm11_00_7777')).toHaveAttribute('aria-selected', 'true')
  await expect(panel('groups').getByRole('option')).toHaveCount(4)
  await panel('files').getByRole('button', { name: 'Delete' }).click()
  await dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(row('files', 'm11_00_7777')).toHaveCount(0)
  expect(existsSync(join(folder, 'project/param/drawparam/m11_00_7777.gparam.dcx'))).toBe(false)

  // Save
  await row('files', 'm11_00_0000').click()
  await expect(panel('groups').getByRole('option')).toHaveCount(4)
  const file = join(folder, 'project/param/drawparam/m11_00_0000.gparam.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  await expect(row('files', 'm11_00_0000*')).toHaveCount(0)
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
