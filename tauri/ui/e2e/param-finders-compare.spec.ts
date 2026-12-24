import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'

// A program of its own, with a project that has files, and another one that has the params as the game has them. The files
// are made by crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
let folder: string
let program: ChildProcess
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-finders-compare-'))
  cpSync(files, folder, { recursive: true })
  cpSync(join(files, 'game'), join(folder, 'other'), { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const add = (guid: string, name: string, path: string, selected: boolean) => {
    const project = {
      ProjectGUID: guid,
      ProjectName: name,
      ProjectType: 7,
      ProjectPath: join(folder, path),
      DataPath: join(folder, 'game'),
      AutoSelect: selected,
      EnableParamEditor: true,
    }
    writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
  }
  add('5d2c1f8a-0b7e-4e0c-9d39-61b1b7b90a01', 'Prosthetics', 'project', true)
  add('5d2c1f8a-0b7e-4e0c-9d39-61b1b7b90a02', 'Untouched', 'other', false)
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

/** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test param-finders-compare`. */
async function picture(page: Page, name: string) {
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
}

const openEditor = async (page: Page) => {
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  await expect(page.getByRole('option', { name: 'EquipParamWeapon' })).toBeVisible({ timeout: 30_000 })
  const lists = { params: '[data-panel="param/params@0"]', rows: '[data-panel="param/rows@0"]' }
  return {
    params: page.locator(lists.params),
    rows: page.locator(lists.rows),
    fields: page.locator('[data-panel="param/fields@0"]'),
    tools: page.locator('[data-panel^="param/tools"]'),
    choose: async (tool: string) => {
      await page.getByRole('combobox', { name: 'The tool to show' }).click()
      await page.getByRole('option', { name: `Search & Edit: ${tool}`, exact: true }).click()
    },
  }
}

test('a search leads to its results', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const { rows, fields, tools, choose } = await openEditor(page)
  await choose('Search')
  await picture(page, '0-tools')
  await tools.getByRole('tab', { name: 'Field Values' }).click()
  await tools.getByRole('textbox', { name: 'Value' }).fill('95')
  await tools.getByRole('textbox', { name: 'Value' }).press('Enter')
  await expect(tools.getByRole('status')).toContainText('Results: 1.')
  await picture(page, '1-values')
  const result = tools.getByRole('option', { name: /attackBasePhysics/ })
  await result.click()
  await expect(rows.getByRole('option', { name: 'Kusabimaru' })).toHaveAttribute('aria-selected', 'true')
  await result.click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Show Only This Field' }).click()
  await expect(fields.getByRole('status')).toHaveText(/^1 \/ /)
  await picture(page, '2-field')

  // From the menu of a row
  await fields.getByRole('search').getByRole('textbox').press('Escape')
  await tools.getByRole('tab', { name: 'Row Names' }).click()
  await rows.getByRole('option', { name: 'Shuriken Wheel' }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Search' }).click()
  await page.getByRole('menuitem', { name: /^Search for References in/ }).click()
  await expect(tools.getByRole('textbox', { name: 'Value' })).toHaveValue('3000')
  const lot = tools.getByRole('option', { name: /lotItemId01/ })
  await lot.click()
  await expect(rows.getByRole('option', { name: /Gun Fort/ })).toHaveAttribute('aria-selected', 'true')
  await picture(page, '3-references')

  // Most rows have a 0 somewhere. Only those on screen are made, and what is above them stays in sight
  await tools.getByRole('textbox', { name: 'Value' }).fill('0')
  await tools.getByRole('textbox', { name: 'Value' }).press('Enter')
  await expect(tools.getByRole('status')).toContainText(/Results: \d{3,}\./)
  await expect(tools.getByRole('option').first()).toBeVisible()
  expect(await tools.getByRole('option').count()).toBeLessThan(100)
  await tools.getByRole('listbox').press('End')
  await expect(tools.getByRole('option', { selected: true })).toBeInViewport()
  await expect(tools.getByRole('status')).toBeInViewport()
  await picture(page, '4-many')

  await tools.getByRole('tab', { name: 'Row ID Sets' }).click()
  await tools.getByRole('textbox', { name: 'ID Set' }).fill('1000 3500')
  await tools.getByRole('button', { name: 'Search', exact: true }).click()
  await expect(tools.getByRole('option', { name: 'EquipParamWeapon' })).toBeVisible()
  await picture(page, '5-sets')
  expect(problems).toEqual([])
})

test('rules mark rows, and are saved with the project', async ({ page }) => {
  const { params, rows, tools, choose } = await openEditor(page)
  await params.getByRole('option', { name: 'EquipParamWeapon' }).click()
  await choose('Modified Filter')
  await expect(tools.getByText('No rules yet.')).toBeVisible()
  await tools.getByRole('button', { name: 'Add Rule' }).click()
  await expect(tools.getByRole('status')).toHaveText('3 matched rows in 1 params')
  const color = (name: string) => rows.getByText(name, { exact: true }).evaluate((text) => getComputedStyle(text).color)
  // The list can be drawn anew just then, and what is gone from the page has no colour
  let yellow = ''
  await expect(async () => {
    yellow = await params.getByText('EquipParamWeapon').evaluate((text) => getComputedStyle(text).color)
    expect(yellow).not.toBe('')
  }).toPass()
  await expect.poll(() => color('Kusabimaru')).toBe(yellow)
  await tools.getByRole('textbox', { name: 'Row Selector' }).fill('id 1000')
  await tools.getByRole('textbox', { name: 'Row Selector' }).press('Tab')
  await expect(tools.getByRole('status')).toHaveText('1 matched rows in 1 params')
  await expect.poll(() => color('New')).not.toBe(yellow)
  expect(await color('Kusabimaru')).toBe(yellow)

  const tree = tools.getByRole('tree')
  await tree.locator('[data-twisty]').click()
  await expect(tree.getByRole('treeitem', { name: '1000' })).toBeVisible()
  await picture(page, '6-filter')
  await tree.getByRole('treeitem', { name: '1000' }).click()
  await expect(rows.getByRole('option', { name: 'Kusabimaru' })).toHaveAttribute('aria-selected', 'true')
  const saved = join(folder, 'project/.smithbox/Workflow/Modified Filter/Modified Filter.json')
  expect(JSON.parse(readFileSync(saved, 'utf8'))).toMatchObject({ Rules: [{ RowSelector: 'id 1000' }] })

  // The search of the list follows the rules
  await rows.getByRole('search').getByRole('textbox').fill('modifiedfilter')
  await expect(rows.getByRole('option')).toHaveCount(1)
  await tools.getByRole('textbox', { name: 'Row Selector' }).fill('prop nothing 1')
  await tools.getByRole('textbox', { name: 'Row Selector' }).press('Enter')
  await expect(tools.getByRole('alert')).toBeVisible()
  await expect(rows.getByText('No row matches the search.')).toBeVisible()
  await picture(page, '7-wrong-rule')
})

test('a report against the game and against another project', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  const { tools } = await openEditor(page)
  const menu = async (...path: string[]) => {
    await page.getByRole('menuitem', { name: 'Tools' }).click()
    for (const name of path) await page.getByRole('menu').getByRole('menuitem', { name, exact: true }).click()
  }
  await menu('Data Comparison', 'Comparison Report', 'View')
  await tools.getByRole('button', { name: 'Generate Report' }).click()
  await expect(tools.getByRole('status')).toContainText('1 of 2 params are different')
  await expect(tools.getByRole('option', { name: /attackBasePhysics.*80 -> 95/ })).toBeVisible()
  await picture(page, '8-report')

  await menu('Data Comparison', 'Param Comparison', 'Select project for param comparison', 'Untouched')
  await tools.getByRole('tab', { name: 'Param Comparison' }).click()
  const loaded = tools.getByRole('list', { name: 'Loaded Projects' })
  await expect(loaded.getByText('Untouched')).toBeVisible()
  await picture(page, '9-projects')
  await tools.getByRole('tab', { name: 'Comparison Report' }).click()
  await tools.getByRole('combobox', { name: /Project to Compare/ }).click()
  await page.getByRole('option', { name: 'Untouched' }).click()
  await tools.getByRole('button', { name: 'Generate Report' }).click()
  await expect(tools.getByRole('status')).toContainText('from Untouched')
  await tools.getByRole('tab', { name: 'Param Comparison' }).click()
  await loaded.getByRole('button', { name: 'Unload' }).click()
  await expect(loaded.getByText('No other project is loaded.')).toBeVisible()
  await tools.getByRole('tab', { name: 'Row Comparison' }).click()
  await picture(page, '10-row')
})
