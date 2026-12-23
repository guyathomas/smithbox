import { spawn, type ChildProcess } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// A program of its own: the others have no project with files. The game's are made by the comparison with C# in ed-param
const fixture = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_bank/ds3.json')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'core-game-read-formats-'))
  const { Files: files } = JSON.parse(readFileSync(fixture, 'utf8')) as { Files: Record<string, string> }
  for (const [path, data] of Object.entries(files)) {
    mkdirSync(dirname(join(folder, path)), { recursive: true })
    writeFileSync(join(folder, path), Buffer.from(data, 'base64'))
  }
  for (const path of ['project', 'data/Projects']) mkdirSync(join(folder, path), { recursive: true })
  const project = {
    ProjectGUID: '0d6a3f0e-7c1b-4a55-8f0e-6a2f6f1f5b21',
    ProjectName: 'Lothric',
    ProjectType: 5,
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test core-game-read-formats`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

test('a file the game cannot load is held back until the user decides', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const saved = join(folder, 'project/Data0.bdt')
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  const fields = page.locator('[data-panel="param/fields@0"]')
  await expect(fields.getByText('Select a row to see its properties.')).toBeVisible({ timeout: 30_000 })
  // DCX_ZSTD, which only newer games can unpack
  await call(page, 'settings/set', { values: { ParamEditor_CompressionOverride: 5 } })

  const { selected } = await call(page, 'project/list', null)
  const unsaved = async () => (await call(page, 'files/unsaved', null, selected)).files.length
  await call(page, 'project/navigate', 'param/select/0/GameProgressParam/200', selected)
  const name = fields.locator('[data-path=Name]').getByRole('textbox')
  await name.fill('Lothric Castle')
  await name.press('Enter')
  await expect.poll(unsaved).toBe(1)

  // The editor says that the save failed, and the window is behind that
  await page.keyboard.press('Control+s')
  const failed = page.locator('dialog:modal')
  await expect(failed).toContainText("Data0.bdt was not saved, as the game can't load it")
  const check = page.getByRole('dialog', { name: 'Game File Check' })
  await expect(check.getByText('Not saved, as the game would refuse or crash on: Data0.bdt')).toBeVisible()
  await expect(check.getByRole('option')).toContainText('compressed with "ZSTD"')
  expect(existsSync(saved)).toBe(false)
  await picture(page, '1-two-dialogs')
  await failed.getByRole('button', { name: 'Close' }).last().click()
  await expect(failed).toHaveCount(0)
  await expect(check).toBeVisible()
  await picture(page, '2-window')

  // It lies over the editor, which can be used meanwhile
  const before = (await check.boundingBox())!
  await page.mouse.move(before.x + 200, before.y + 12)
  await page.mouse.down()
  await page.mouse.move(before.x + 150, before.y + 92, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await check.boundingBox())!.x).toBeCloseTo(before.x - 50)
  expect((await check.boundingBox())!.y).toBeCloseTo(before.y + 80)
  await page.mouse.move(before.x - 50 + before.width - 3, before.y + 80 + before.height - 3)
  await page.mouse.down()
  await page.mouse.move(before.x - 50 + before.width - 153, before.y + 80 + before.height - 103, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await check.boundingBox())!.width).toBeCloseTo(before.width - 150)
  await picture(page, '3-moved')

  await check.getByRole('button', { name: "Don't Save" }).click()
  await expect(check).toHaveCount(0)
  expect(existsSync(saved)).toBe(false)
  expect(await unsaved()).toBe(1)

  // The shortcut works right after the window has closed: the focus is back in the editor
  await page.keyboard.press('Control+s')
  await failed.getByRole('button', { name: 'Close' }).last().click()
  await check.getByRole('button', { name: 'Save Anyway' }).click()
  await expect(check).toHaveCount(0)
  expect(existsSync(saved)).toBe(true)

  // The file isn't held again, and the problem isn't new
  await page.keyboard.press('Control+s')
  await expect.poll(unsaved).toBe(0)
  await expect(failed).toHaveCount(0)
  await expect(check).toHaveCount(0)
  expect(problems).toEqual([])
})
