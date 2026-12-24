import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'

// The Aliases and Enums pages with the real data of Sekiro, from an edit to the saved file. A program of its own: the
// others have no project with files, and the settings are for all of a program
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
const guid = '6a0c1f5e-2f0d-4a83-9d39-5b8e6f3a7c21'
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'core-metadata-ui-'))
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
  const args = ['run', '--locked', '-p', 'headless', '--', '--port', '0', '--ui', 'dist-e2e', '--data']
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test core-metadata-ui`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

interface SavedAlias {
  ID: string
  Name: string
  Tags: string[]
}
const saved = <T>(path: string) => {
  const file = join(folder, 'project/.smithbox/Assets', path)
  return existsSync(file) ? (JSON.parse(readFileSync(file, 'utf8')) as T) : undefined
}
const aliases = () => saved<SavedAlias[]>('Aliases/Characters.json') ?? []

/** The first texts of the rows on screen. */
const ids = (rows: Locator) =>
  rows.getByRole('option').evaluateAll((all) => all.map((row) => row.querySelector('input')?.value))

const tab = (page: Page, name: string) => page.getByRole('tab').filter({ hasText: name })

test('aliases and enums are edited, undone and saved', async ({ page }) => {
  test.setTimeout(60_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(`${url}/index.html`)

  // Without a project there is nothing to show
  await tab(page, 'Aliases').click()
  const panel = page.locator('[data-panel="project/aliases@0"]')
  await expect(panel.getByText("This project isn't loaded")).toBeVisible()
  await picture(page, 'metadata-1-no-project')
  await tab(page, 'Projects').click()
  await page.getByText('Prosthetics').first().dblclick()
  await expect(page.locator('header strong')).toHaveText('Prosthetics', { timeout: 60_000 })
  await tab(page, 'Aliases').click()

  // Pick a type
  const types = panel.getByRole('listbox').first()
  await types.getByRole('option').filter({ hasText: 'Characters' }).click()
  const rows = panel.getByRole('listbox', { name: 'Characters' })
  const status = panel.getByRole('status')
  await expect(rows.getByRole('option').first()).toBeVisible()
  const all = await status.textContent()
  const first = (await ids(rows))[0]!
  await picture(page, 'metadata-2-aliases')

  // Edit a name in place: it's applied when it is left
  const name = rows.getByRole('textbox', { name: `Name: ${first}`, exact: true })
  const before = await name.inputValue()
  await name.fill('Wolf of the browser')
  await name.press('Tab')
  await expect(types.getByRole('option').filter({ hasText: 'Characters' })).toContainText('*')
  await picture(page, 'metadata-3-edited')

  // Undo and redo with the keys, from the list
  await rows.getByRole('option').first().locator('.handle').click()
  await page.keyboard.press('Control+z')
  await expect(name).toHaveValue(before)
  await expect(types.getByRole('option').filter({ hasText: 'Characters' })).not.toContainText('*')
  await page.keyboard.press('Control+y')
  await expect(name).toHaveValue('Wolf of the browser')

  // Copies and removals act on the selected ones
  await page.keyboard.press('Control+d')
  await expect(status).not.toHaveText(all!)
  await page.keyboard.press('Delete')
  await expect(status).toHaveText(all!)

  // Also when the keys come faster than the answers
  await rows.getByRole('option').first().locator('.handle').click()
  for (const key of ['Shift+ArrowDown', 'Shift+ArrowDown', 'Delete']) await page.keyboard.press(key)
  const number = (text: string | null) => Number(/\d+/.exec(text!)![0])
  await expect.poll(async () => number(await status.textContent())).toBe(number(all) - 3)
  await page.keyboard.press('Control+z')
  await expect(status).toHaveText(all!)

  // A new one, which the search would hide
  const search = panel.getByRole('textbox', { name: /Filter/ }).last()
  await search.fill('browser')
  await expect.poll(() => ids(rows)).toEqual([first])
  await panel.getByRole('button', { name: /Add/ }).click()
  await expect(search).toHaveValue('')
  const added = rows.getByRole('option', { selected: true })
  // Not the row that was selected before
  await expect(added.getByRole('textbox').nth(0)).not.toHaveValue(first)
  await added.getByRole('textbox').nth(0).fill('a0001')
  await added.getByRole('textbox').nth(0).press('Tab')
  await added.getByRole('textbox').nth(1).fill('New one')
  await added.getByRole('textbox').nth(1).press('Tab')
  // Saving applies what is still being typed
  await added.getByRole('textbox').nth(2).fill(' one,two, ')
  await page.keyboard.press('Control+s')
  await expect
    .poll(() => aliases().find(({ ID }) => ID === 'a0001'))
    .toMatchObject({ Name: 'New one', Tags: ['one', 'two'] })
  expect(aliases().find(({ ID }) => ID === first)?.Name).toBe('Wolf of the browser')
  await expect(types.getByRole('option').filter({ hasText: 'Characters' })).not.toContainText('*')

  await expect(added.getByRole('textbox').nth(2)).toHaveValue('one, two')
  await picture(page, 'metadata-4-added')

  // Sorting is a step like the others. All of this type are on screen
  await types.getByRole('option').filter({ hasText: 'Map Names' }).click()
  const maps = panel.getByRole('listbox', { name: 'Map Names' })
  await expect(maps.getByRole('option').first()).toBeVisible()
  const [renamed, ...others] = await ids(maps)
  await maps.getByRole('textbox', { name: `ID: ${renamed}`, exact: true }).fill('z99')
  await panel.getByRole('button', { name: /Sort/ }).click()
  await expect.poll(() => ids(maps)).toEqual([...others, 'z99'])
  await panel.getByRole('menuitem', { name: 'Edit' }).click()
  await picture(page, 'metadata-5-menu')
  await page.getByRole('menuitem', { name: 'Undo: Sort' }).click()
  await expect.poll(() => ids(maps)).toEqual(['z99', ...others])
  await panel.getByRole('menuitem', { name: 'Edit' }).click()
  await page.getByRole('menuitem', { name: 'Undo: Edit' }).click()
  await expect.poll(() => ids(maps)).toEqual([renamed, ...others])

  // Looking only
  await panel.getByRole('button', { name: /Read/ }).click()
  await expect(maps.getByRole('textbox')).toHaveCount(0)
  await picture(page, 'metadata-6-read-only')

  // The enums of the params
  await tab(page, 'Enums').click()
  const enums = page.locator('[data-panel="project/enums@0"]')
  const names = enums.getByRole('listbox').first()
  await expect(names.getByRole('option').first()).toBeVisible({ timeout: 60_000 })
  await names.getByRole('option').first().click()
  const options = enums.getByRole('listbox').nth(1)
  await expect(options.getByRole('option').first()).toBeVisible()
  const option = options.getByRole('option').first().getByRole('textbox').nth(1)
  await option.fill('Name of the browser')
  await option.press('Tab')
  await expect(names.getByRole('option').first()).toContainText('*')
  await picture(page, 'metadata-7-enums')

  // Drag the first behind the third
  const order = await ids(options)
  await options
    .getByRole('option')
    .nth(0)
    .locator('.handle')
    .dragTo(options.getByRole('option').nth(2), {
      targetPosition: { x: 40, y: 24 },
    })
  await expect.poll(async () => (await ids(options)).slice(0, 3)).toEqual([order[1], order[2], order[0]])
  await page.keyboard.press('Control+z')
  await expect.poll(async () => (await ids(options)).slice(0, 3)).toEqual(order.slice(0, 3))
  await enums.getByRole('menuitem', { name: 'File' }).click()
  await page.getByRole('menuitem', { name: /^Save/ }).first().click()
  await expect(names.getByRole('option').first()).not.toContainText('*')
  expect(problems).toEqual([])
})
