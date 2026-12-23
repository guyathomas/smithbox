import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// A program of its own: the others have no project of Armored Core VI. Its files are made by
// parity-app/Generators/ParamAcAssembly.cs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/ac_assembly/project')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-ac-assembly-'))
  cpSync(files, folder, { recursive: true })
  for (const name of ['project', 'data/Projects']) mkdirSync(join(folder, name), { recursive: true })
  const project = {
    ProjectGUID: '0c6f3f52-7a1e-4d0b-9f43-5d1f0f6c9a37',
    ProjectName: 'Rubicon',
    ProjectType: 9,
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-ac-assembly`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

test('the design of an AC', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1500, height: 1000 })
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  const tool = page.locator('[data-panel^="param/tools"]')
  // Other tools may be there too
  const choice = tool.getByRole('combobox', { name: 'The tool to show' })
  const nothing = tool.getByText('Select a CharaInitParam row.')
  await expect(choice.or(nothing).first()).toBeVisible({ timeout: 30_000 })
  if (await choice.count()) {
    await choice.click()
    await page.getByRole('option', { name: 'AC Assembly' }).click()
  }
  await expect(nothing).toBeVisible()
  await picture(page, '0-nothing')

  const { selected } = await call(page, 'project/list', null)
  const select = (row: number) => call(page, 'project/navigate', `param/select/0/CharaInitParam/${row}`, selected)
  const field = (name: string) => tool.getByRole('textbox', { name, exact: true })
  const button = (name: string | RegExp) => tool.getByRole('button', { name, exact: true })
  const status = tool.getByText('Unsaved changes')
  const binder = join(folder, 'project/param/asmparam/asmparam.designbnd.dcx')

  await select(1200)
  await expect(field('AC Name')).toHaveValue('LOADER 4')
  await expect(button('Save Designs')).toHaveAttribute('aria-disabled', 'true')
  await picture(page, '1-design')

  // A name, by Tab, and one that is given up
  await field('AC Name').fill('NIGHTFALL')
  await field('AC Name').press('Tab')
  await expect(status).toBeVisible()
  await field('Data Name').fill('never')
  await field('Data Name').press('Escape')
  await expect(field('Data Name')).toHaveValue('Rookie')

  // A part from the list
  const head = tool.getByRole('button', { name: /^Head: (?!Open)/ })
  const before = await field('Head').inputValue()
  await head.click()
  const popup = page.getByRole('dialog', { name: 'Head' })
  await expect(popup.getByRole('option').first()).toBeVisible()
  await picture(page, '2-picker')
  await popup.getByRole('button', { name: '(empty)' }).click()
  await expect(field('Head')).toHaveValue('-1')
  await expect(head).toHaveAccessibleName('Head: (empty)')
  await head.click()
  await popup.getByRole('textbox').fill(before)
  await popup.getByRole('option').getByRole('button').first().click()
  await expect(field('Head')).toHaveValue(before)
  await field('Head').fill('many')
  await field('Head').press('Enter')
  await expect(tool.getByRole('alert')).toBeVisible()
  await field('Head').press('Escape')

  // By the keyboard: the first one that the search finds
  const arm = tool.getByRole('button', { name: 'R-Arm Unit: Rifle' })
  for (const keys of [['Enter'], ['ArrowDown', 'Enter']]) {
    await arm.click()
    await page.keyboard.type('blade')
    for (const key of keys) await page.keyboard.press(key)
    await expect(field('R-Arm Unit')).toHaveValue('20000')
    await page.keyboard.press('Control+z')
    await expect(arm).toBeVisible()
  }

  // A colour: one step, however long it is picked
  await tool.getByText('Record 2', { exact: true }).click()
  const main = tool.getByRole('button', { name: /^Main: / })
  const old = await main.getAttribute('aria-label')
  await main.click()
  const hue = page.getByRole('slider', { name: 'Hue' })
  await hue.fill('120')
  await hue.fill('200')
  await picture(page, '3-colour')
  await page.getByRole('textbox', { name: 'Colour as #RRGGBB' }).fill('#336699FF')
  await page.getByRole('textbox', { name: 'Colour as #RRGGBB' }).press('Enter')
  await tool.getByText('Parts', { exact: true }).click()
  await expect(main).toHaveAccessibleName('Main: #336699FF')
  await page.keyboard.press('Control+z')
  await expect(main).toHaveAccessibleName(old!)
  await page.keyboard.press('Control+z')
  await expect(field('Head')).toHaveValue('-1')
  await page.keyboard.press('Control+z')
  await page.keyboard.press('Control+z')
  await expect(field('AC Name')).toHaveValue('LOADER 4')
  await expect(status).toBeHidden()

  // Its own save
  await field('AC Name').fill('NIGHTFALL')
  await field('AC Name').press('Enter')
  await expect(status).toBeVisible()
  expect(existsSync(binder)).toBe(false)
  await button('Save Designs').click()
  await expect(status).toBeHidden()
  expect(existsSync(binder)).toBe(true)

  // A row without a design
  await select(1100)
  await expect(field('Design ID')).toHaveValue('1100')
  await field('Design ID').fill('1200')
  await field('Design ID').press('Tab')
  await expect(tool.getByText(/This ID already has a design: 1200: /)).toBeVisible()
  await picture(page, '4-taken')
  await field('Design ID').fill('1101')
  await field('Design ID').press('Tab')
  await picture(page, '5-new')
  await button('Create Design').click()
  await expect(tool.getByText('assemDataID: 1101')).toBeVisible()
  await expect(tool.getByText('File: 1101.design (ASMC, Assemble version 3)')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(field('Design ID')).toHaveValue('1101')
  await page.keyboard.press('Control+y')
  await expect(tool.getByText('assemDataID: 1101')).toBeVisible()
  await expect(status).toBeVisible()

  // It is saved with the params
  const written = statSync(binder).mtimeMs
  await page.keyboard.press('Control+s')
  await expect(status).toBeHidden()
  expect(statSync(binder).mtimeMs).toBeGreaterThan(written)
  expect(existsSync(join(folder, 'project/regulation.bin'))).toBe(true)

  await select(1300)
  await expect(tool.getByRole('alert')).toContainText("Couldn't read 01300.design")
  await picture(page, '6-damaged')

  // To the row of a part
  await select(1200)
  await page.setViewportSize({ width: 1000, height: 800 })
  await picture(page, '7-narrow')
  await tool.getByRole('button', { name: 'Head: Open this row in a new view.' }).click()
  await expect(tool.getByText('Select a CharaInitParam row.')).toBeVisible()
  expect(problems).toEqual([])
})
