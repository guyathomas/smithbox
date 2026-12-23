import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// A program of its own: the others have no project with files. The files are made by crates/ed-param/tests/upgrader.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/upgrader/project')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-upgrader-'))
  for (const side of ['game', 'project']) cpSync(join(files, side), join(folder, side), { recursive: true })
  cpSync(join(files, 'kept'), join(folder, 'data/Param Upgrader/ER/Snapshots/19000001'), { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const project = {
    ProjectGUID: '2f0a4a0c-9d4b-4c0e-8a55-6f3e6f0f7b21',
    ProjectName: 'Convergence',
    ProjectType: 8,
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-upgrader`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

test('a project from an older version of the game', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  const tools = page.locator('[data-panel="param/tools"]')
  await expect(tools).toBeVisible({ timeout: 30_000 })
  await page.keyboard.press('Escape')

  // Other tools may be there too
  const choice = tools.getByRole('combobox', { name: 'The tool to show' })
  const about = tools.getByText('Project Param Version: 1.90.0.0001')
  await expect(choice.or(about).first()).toBeVisible()
  if (await choice.count()) {
    await choice.click()
    await page.getByRole('option', { name: 'Upgrader' }).click()
  }
  await expect(about).toBeVisible()
  await expect(tools.getByText('Game Param Version: 1.90.0.0003')).toBeVisible()

  // No diff leads from one to the other, so it is made from the copy that was kept
  const check = tools.getByRole('button', { name: 'Check for Conflicts' })
  await check.click()
  await expect(tools.getByText('Smithbox has no upgrade data that reaches version 1.90.0.0003.')).toBeVisible()
  await expect(tools.getByText('Kept copy (1.90.0.0001)')).toBeVisible()
  await picture(page, '1-missing')
  await tools.getByRole('button', { name: 'Generate' }).click()
  await expect(tools.getByText('Made the upgrade data for 1.90.0.0001 to 1.90.0.0003')).toBeVisible()
  await expect(tools.getByText('Smithbox has no upgrade data')).toHaveCount(0)

  // A conflict leads to its row
  await check.click()
  await expect(tools.getByText('Ready: 1 version steps, 3 conflicts.')).toBeVisible()
  await expect(tools.getByText('Upgrade steps: 1.90.0.0001 > 1.90.0.0003')).toBeVisible()
  await expect(tools.getByText('so the upgrade leaves them out: ActionButtonParam')).toBeVisible()
  const conflicts = tools.getByRole('tree', { name: 'Conflicts' })
  await conflicts.getByText('EquipParamAccessory (3)').click()
  await expect(conflicts.getByRole('treeitem')).toHaveCount(4)
  await conflicts.getByText('Row 100, weight').click()
  const row = page.locator('[data-panel="param/rows@0"]').getByRole('option', { selected: true })
  await expect(row).toContainText('Row 100')
  await picture(page, '2-conflicts')

  // An edit makes the check worthless
  const weight = page.locator('[data-panel="param/fields@0"] [data-path="weight"]').last().getByRole('textbox')
  await expect(weight).toHaveValue('5')
  await weight.fill('6')
  await weight.press('Tab')
  await expect(tools.getByText('The params were changed after the check. Check for conflicts again.')).toBeVisible()
  const apply = tools.getByRole('button', { name: 'Apply Upgrade' })
  await expect(apply).toHaveAttribute('aria-disabled', 'true')
  await picture(page, '3-changed')
  await check.click()
  await expect(tools.getByText('Ready: 1 version steps, 3 conflicts.')).toBeVisible()

  const regulation = join(folder, 'project/regulation.bin')
  const before = readFileSync(regulation)
  await apply.click()
  await expect(tools.getByText('The upgrade was applied.')).toBeVisible()
  await expect(tools.getByText('Project Param Version: 1.90.0.0003')).toBeVisible()
  await expect(tools.getByText("The params don't need upgrading.")).toBeVisible()
  await expect(weight).toHaveValue('6')
  expect(readFileSync(regulation).equals(before)).toBe(false)
  expect(existsSync(`${regulation}.prev`)).toBe(true)
  expect(readFileSync(`${regulation}.prev`).equals(before)).toBe(true)
  await picture(page, '4-applied')
  expect(problems).toEqual([])
})
