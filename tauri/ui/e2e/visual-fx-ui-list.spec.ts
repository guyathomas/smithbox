import { existsSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { approveRetry, editorProject } from './editor-project'

// The list of effects from its search to a save, with a copy, a deletion, an import and the tools. The files are made by
// crates/ed-fx/tests/ui_list.rs: 300 starts 900, and the project has changed 301 and added 302
const project = editorProject({
  name: 'visual-fx-ui-list',
  editor: 'fx',
  files: '../../crates/ed-fx/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableFxEditor: true },
})

test('effects are found, copied, deleted and imported', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const effects = project.panel(page, 'effects')
  const row = (id: number) => project.row(page, 'effects', `f${String(id).padStart(9, '0')}`)
  const rows = effects.getByRole('option')
  const tools = page.locator('[data-panel^="fx/tools"]')
  const dialog = page.getByRole('dialog')
  const item = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const answer = async (path: string) => {
    const args = [{ kind: 'Paths', paths: [path] }]
    const data = { name: 'test/answer-dialogs', project: null, args }
    expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
  }
  const filter = async (name: string) => {
    await effects.getByRole('combobox').click()
    await page.getByRole('option', { name, exact: true }).click()
  }

  await expect(rows).toHaveCount(6)
  await expect(row(300)).toContainText('[2 binders]')
  await filter('Added')
  await expect(rows).toHaveCount(1)
  await expect(row(302)).toBeVisible()
  await filter('All Effects')
  const search = effects.getByRole('textbox', { name: /^Search effects/ })
  await search.fill('c2040')
  await expect(rows).toHaveCount(2)
  await search.fill('')
  await expect(rows).toHaveCount(6)

  // A copy into another binder
  await row(300).click()
  await expect(row(300)).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Control+d')
  await expect(dialog.getByRole('textbox', { name: 'Effect ID' })).toHaveValue('303')
  // Only those on screen are in the page
  for (const [name, isIn] of [
    ['commoneffects', false],
    ['c2040', false],
    ['m10', true],
  ] as const) {
    await dialog.getByRole('textbox', { name: 'Filter binders' }).fill(`sfxbnd_${name}`)
    await dialog.getByRole('checkbox', { name: `sfxbnd_${name}`, exact: true }).setChecked(isIn)
  }
  await project.picture(page, '1-duplicate')
  await dialog.getByRole('button', { name: 'Duplicate', exact: true }).click()
  await expect(row(303)).toHaveAttribute('aria-selected', 'true')
  await expect(row(303)).toContainText('*')

  // Another number for the effect that 300 starts
  await row(900).click({ button: 'right' })
  await item('Change ID').click()
  await expect(dialog.getByRole('checkbox', { name: /^Point the 2 effect/ })).toBeChecked()
  await dialog.getByRole('textbox', { name: 'Effect ID' }).fill('950')
  await dialog.getByRole('button', { name: 'Change ID' }).click()
  await expect(row(950)).toHaveAttribute('aria-selected', 'true')
  await expect(row(900)).toHaveCount(0)
  await row(950).click({ button: 'right' })
  await item('Used By').click()
  await expect(item(/^f000000300/)).toBeVisible()
  await project.picture(page, '2-used-by')
  await item(/^f000000300/).click()
  await expect(row(300)).toHaveAttribute('aria-selected', 'true')
  await expect(row(300)).toContainText('*')

  // Against the game, and back to it
  await row(301).click({ button: 'right' })
  await item('Compare with Vanilla').click()
  await expect(dialog.getByText(/difference\(s\)/)).toBeVisible()
  await project.picture(page, '3-compare')
  await dialog.getByRole('button', { name: 'Close' }).last().click()
  await row(301).click({ button: 'right' })
  await item('Revert to Vanilla').click()
  await expect(row(301)).toContainText('*')

  // To a file, and in again as another
  const file = join(project.folder(), 'f000000700.fxr')
  await answer(file)
  await row(301).click({ button: 'right' })
  await item('Export .fxr').click()
  await expect(() => expect(existsSync(file) && statSync(file).size > 0).toBe(true)).toPass()
  await answer(file)
  await effects.getByRole('button', { name: 'Import .fxr' }).click()
  await expect(dialog.getByRole('textbox', { name: 'Effect ID' })).toHaveValue('700')
  await dialog.getByRole('button', { name: 'Import', exact: true }).click()
  await expect(row(700)).toHaveAttribute('aria-selected', 'true')

  // Gone, with what would miss it, and back
  await row(302).click()
  await expect(row(302)).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Delete')
  await expect(dialog.getByText('In 1 binder(s)')).toBeVisible()
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(row(302)).toHaveCount(0)

  // An alias, and the binders as headings
  await row(700).click({ button: 'right' })
  await item('Edit Alias').click()
  await dialog.getByRole('textbox').fill('My smoke')
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(row(700)).toContainText('My smoke')
  await effects.getByRole('button', { name: 'Options of the effect list' }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Group by Binder' }).click()
  await page.keyboard.press('Escape')
  await expect(effects.getByText(/^sfxbnd_c2040\*? \(\d\)/)).toBeVisible()
  await expect(rows.filter({ hasText: 'f000000' })).toHaveCount(0)
  await search.fill('700')
  await expect(row(700).first()).toBeVisible()
  await project.picture(page, '4-grouped')
  await search.fill('')

  // The check of the project
  await effects.getByRole('button', { name: 'Project Check' }).click()
  await expect(dialog.getByText(/changed effect\(s\) checked/)).toBeVisible()
  await project.picture(page, '5-check')
  await dialog.getByRole('button', { name: 'Close' }).last().click()

  // The tools
  await tools.getByRole('button', { name: 'Search', exact: true }).first().click()
  await tools.getByRole('textbox', { name: 'Action', exact: true }).fill('132')
  await page.keyboard.press('Enter')
  await expect(tools.getByText(/^\d+ found/)).toBeVisible()
  await tools
    .getByRole('button', { name: /^f000000300 / })
    .first()
    .click()
  await expect(row(300).first()).toHaveAttribute('aria-selected', 'true')
  await tools.getByRole('button', { name: 'References', exact: true }).click()
  await expect(tools.getByRole('button', { name: /^f000000950/ })).toBeVisible()
  await expect(tools.getByRole('button', { name: 'Viewport resources', exact: true })).toBeVisible()
  await tools.getByRole('button', { name: 'Resources', exact: true }).click()
  await expect(tools.getByText(/^\d+ resource\(s\)/)).toBeVisible()
  await project.picture(page, '6-tools')
  await tools.getByRole('button', { name: 'Effects Using It' }).first().click()
  await expect(effects.getByRole('combobox')).toContainText('Uses Resource')
  await expect(row(300).first()).toBeVisible()

  const saved = (binder: string) => project.path(`sfx/sfxbnd_${binder}.ffxbnd.dcx`)
  const before = readFileSync(saved('commoneffects'))
  await page.keyboard.press('Control+s')
  // The values in the made-up effects are rightly refused
  for (const binder of ['c2040', 'commoneffects', 'm10'])
    await expect(dialog.getByRole('alert')).toContainText(`sfx/sfxbnd_${binder}.ffxbnd.dcx`, { timeout: 30_000 })
  await approveRetry(page, 'sfx/sfxbnd_commoneffects.ffxbnd.dcx')
  await page.keyboard.press('Control+s')
  await expect(() => {
    expect(readFileSync(saved('commoneffects')).equals(before)).toBe(false)
    expect(existsSync(saved('m10')) && existsSync(saved('c2040'))).toBe(true)
  }).toPass({ timeout: 60_000 })
  expect(problems).toEqual([])
})
