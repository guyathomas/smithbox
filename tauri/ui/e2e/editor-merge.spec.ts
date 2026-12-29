import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { approveRetry, editorProject } from './editor-project'

async function openMerge(page: Page, editor: string) {
  const tools = page.locator(`[data-panel^="${editor}/tools"]`)
  const merge = tools.getByRole('navigation').getByRole('button', { name: 'Merge', exact: true })
  const dropdown = tools.getByRole('combobox', { name: /^The tool to show/ })
  await expect(merge.or(dropdown)).toBeVisible()
  if (await merge.isVisible()) await merge.click()
  else {
    await dropdown.click()
    await page.getByRole('option', { name: /: Merge$/ }).click()
  }
  return tools
}

async function choose(page: Page, path: string) {
  const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [path] }] }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
}

// Use the fixture's edited files as a second mod, leaving a fresh project on the same game.
for (const [editor, game, enabled, file] of [
  ['gparam', 7, 'EnableGparamEditor', 'param/drawparam/m11_00_0000.gparam.dcx'],
  ['emevd', 5, 'EnableEmevdEditor', 'event/m30_00_00_00.emevd.dcx'],
  ['material', 8, 'EnableMaterialEditor', 'material/allmaterial.matbinbnd.dcx'],
  ['tae', 8, 'EnableTimeActEditor', 'chr/c0000.anibnd.dcx'],
  ['fx', 8, 'EnableFxEditor', 'sfx/sfxbnd_commoneffects.ffxbnd.dcx'],
] as const) {
  test.describe(editor, () => {
    const project = editorProject({
      name: `${editor}-merge`,
      editor,
      files: `../../crates/ed-${editor}/tests/fixtures/ui_project`,
      game,
      enables: { [enabled]: true },
    })

    test('review and apply changes from a mod', async ({ page }) => {
      test.setTimeout(600_000)
      const problems: string[] = []
      page.on('pageerror', (error) => problems.push(error.message))
      const incoming = join(project.folder(), 'incoming')
      renameSync(project.path(''), incoming)
      mkdirSync(project.path(''))
      const game = join(project.folder(), 'game')
      if (editor === 'emevd') {
        // m10 is a mod-only script in DS3. Use a path from the game's file list for both copies.
        for (const folder of [game, incoming])
          renameSync(join(folder, 'event/m10_00_00_00.emevd.dcx'), join(folder, file))
      }
      const input = readFileSync(join(incoming, file))
      const original = readFileSync(join(game, file))
      await page.setViewportSize({ width: 1720, height: 1000 })
      await project.open(page)
      const tools = await openMerge(page, editor)
      const single = editor === 'material'
      await tools.getByRole('radio', { name: single ? 'Material or binder file' : 'Mod Folder', exact: true }).click()
      await choose(page, single ? join(incoming, file) : incoming)
      await tools.getByRole('button', { name: single ? /^Browse\.\.\.$/ : /^Browse Folder/ }).click()
      await tools.getByRole('button', { name: 'Analyse', exact: true }).click()
      await expect(tools.getByRole('status').filter({ hasText: /[1-9]\d* files · / })).toBeVisible({ timeout: 30_000 })
      await project.picture(page, 'review')
      await tools.getByRole('button', { name: 'Apply', exact: true }).click()
      const applied = tools
        .getByRole('status')
        .filter({ hasText: /applied [1-9]|[1-9]\d* changes applied|Merged: [1-9]/i })
      await expect(applied).toBeVisible({ timeout: 30_000 })
      await project.picture(page, 'applied')
      expect(existsSync(project.path(file))).toBe(false)
      const saveAll = async () => {
        await page.getByRole('menuitem', { name: 'File', exact: true }).click()
        await page.getByRole('menuitem', { name: /^Save All/ }).click()
      }
      await saveAll()
      if (editor === 'material' || editor === 'tae' || editor === 'fx') {
        // The unreadable material, dummy animations and synthetic effects require another reviewed write.
        await approveRetry(page, file)
        expect(existsSync(project.path(file))).toBe(false)
        await saveAll()
      }
      await expect.poll(() => existsSync(project.path(file)), { timeout: 30_000 }).toBe(true)
      expect(readFileSync(project.path(file)).equals(original)).toBe(false)
      if (editor === 'fx') {
        const added = project.row(page, 'effects', 'f000000302')
        await expect(added).toBeVisible()
        await added.click()
        await page.keyboard.press('Control+z')
        await expect(added).toHaveCount(0)
        const merged = readFileSync(project.path(file))
        await saveAll()
        await approveRetry(page, file)
        expect(readFileSync(project.path(file)).equals(merged)).toBe(true)
        await saveAll()
        await expect.poll(() => readFileSync(project.path(file)).equals(merged), { timeout: 30_000 }).toBe(false)
        await project.open(page)
        await expect(project.row(page, 'effects', 'f000000301')).toBeVisible()
        await expect(added).toHaveCount(0)
      }
      expect(readFileSync(join(game, file)).equals(original)).toBe(true)
      expect(readFileSync(join(incoming, file)).equals(input)).toBe(true)
      expect(problems).toEqual([])
    })
  })
}

test.describe('param', () => {
  const project = editorProject({
    name: 'param-merge',
    editor: 'param',
    files: '../../crates/ed-param/tests/fixtures/upgrader/project',
    game: 8,
    enables: { EnableParamEditor: true },
  })

  test('review a regulation export before replacing it, then import the same changes', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    const base = join(project.folder(), 'game/regulation.bin')
    const source = join(project.folder(), 'incoming.bin')
    const output = join(project.folder(), 'merged.bin')
    // Use the prior version of the game as the base, matching the edited fixture.
    renameSync(base, join(project.folder(), 'new-version.bin'))
    renameSync(join(project.folder(), 'kept/regulation.bin'), base)
    renameSync(project.path('regulation.bin'), source)
    const original = readFileSync(base)
    const incoming = readFileSync(source)
    writeFileSync(output, 'previous export')
    await project.open(page)
    const tools = await openMerge(page, 'param')
    const button = (name: string) => tools.getByRole('button', { name, exact: true })
    await choose(page, source)
    await button('Add regulations').click()
    await button('Analyze Sources').click()
    const destination = tools.getByRole('textbox', { name: 'Output Path', exact: true })
    await destination.fill(output)
    await destination.press('Tab')
    const build = button('Build Regulation')
    await build.click()
    const dialog = page.getByRole('dialog')
    await expect(dialog).toContainText('merged.bin', { timeout: 30_000 })
    await project.picture(page, 'replacement')
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
    expect(readFileSync(output, 'utf8')).toBe('previous export')
    await build.click()
    await dialog.getByRole('button', { name: 'Overwrite' }).click()
    await expect(tools.getByText(`Wrote the merged regulation to: ${output}`)).toBeVisible({ timeout: 30_000 })
    expect(readFileSync(output).length).toBeGreaterThan(100)
    expect(readFileSync(output).equals(original)).toBe(false)
    await button('Import Merged Changes').click()
    await expect(tools.getByText(/Imported the merged changes into this project/)).toBeVisible({ timeout: 30_000 })
    expect(readFileSync(source).equals(incoming)).toBe(true)
    expect(readFileSync(base).equals(original)).toBe(true)
    expect(existsSync(project.path('regulation.bin'))).toBe(false)
    expect(problems).toEqual([])
  })
})

test.describe('esd', () => {
  const project = editorProject({
    name: 'esd-merge',
    editor: 'esd',
    files: '../../crates/ed-esd/tests/fixtures/ui_project',
    game: 5,
    enables: { EnableEsdEditor: true },
  })

  test('merge a changed event flag from a saved talk binder and undo the merge', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await project.open(page)
    const file = (name: string) => project.panel(page, 'files').getByRole('treeitem').filter({ hasText: name })
    const states = project.panel(page, 'states')
    const flag = states.getByRole('option').filter({ hasText: 'SetEventFlag' }).first()
    const value = (n: string) => flag.getByText(n, { exact: true })
    await file('m30_00_00_00').click()
    await page.keyboard.press('ArrowRight')
    await file('t300000').click()
    await value('70').click()
    const input = page.getByRole('dialog').getByRole('textbox')
    await input.fill('72')
    await input.press('Enter')
    await page.keyboard.press('Escape')
    await expect(value('72')).toBeVisible()
    const path = 'script/talk/m30_00_00_00.talkesdbnd.dcx'
    const output = project.path(path)
    const save = async () => {
      await expect(file('m30_00_00_00')).toContainText('*')
      await page.keyboard.press('Control+s')
      await expect(file('m30_00_00_00')).not.toContainText('*', { timeout: 30_000 })
    }
    await save()
    await expect.poll(() => existsSync(output), { timeout: 30_000 }).toBe(true)
    const incoming = join(project.folder(), 'incoming', path)
    mkdirSync(join(project.folder(), 'incoming/script/talk'), { recursive: true })
    const bytes = readFileSync(output)
    writeFileSync(incoming, bytes)
    await page.keyboard.press('Control+z')
    await expect(value('70')).toBeVisible()
    await save()
    await expect.poll(() => readFileSync(output).equals(bytes), { timeout: 30_000 }).toBe(false)

    const tools = await openMerge(page, 'esd')
    await tools.getByRole('radio', { name: 'File', exact: true }).click()
    await choose(page, incoming)
    await tools.getByRole('button', { name: 'Choose File' }).click()
    await tools.getByRole('button', { name: 'Analyse' }).click()
    await expect(tools.getByRole('status').filter({ hasText: /1 changed/ })).toBeVisible({ timeout: 30_000 })
    await project.picture(page, 'review')
    await tools.getByRole('button', { name: 'Apply', exact: true }).click()
    await expect(tools.getByRole('status').filter({ hasText: /Applied 1 changes/ })).toBeVisible()
    await expect(value('72')).toBeVisible()
    await project.picture(page, 'applied')
    await states.getByRole('listbox').focus()
    await page.keyboard.press('Control+z')
    await expect(value('70')).toBeVisible()
    expect(readFileSync(incoming).equals(bytes)).toBe(true)
    expect(problems).toEqual([])
  })
})

test.describe('behavior', () => {
  const project = editorProject({
    name: 'behavior-merge',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('merge a graph from a second behavior binder, undo, redo and save', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    const file = 'chr/c2010.behbnd.dcx'
    const incoming = join(project.folder(), 'incoming.behbnd.dcx')
    const original = readFileSync(join(project.folder(), 'game', file))
    renameSync(project.path(file), incoming)
    const source = readFileSync(incoming)
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const graph = project.row(page, 'files', 'c9997')
    await graph.click()
    const tools = await openMerge(page, 'behavior')
    const button = (name: string) => tools.getByRole('button', { name, exact: true })
    await choose(page, incoming)
    await button('Pick File...').click()
    await button('Analyze').click()
    const info = tools.getByText(/[1-9]\d* of [1-9]\d* changes selected/)
    await expect(info).toBeVisible({ timeout: 30_000 })
    await project.picture(page, 'review')
    await button('Apply').click()
    await expect(tools.getByRole('status').filter({ hasText: /Applied [1-9]\d* changes to/ })).toBeVisible({
      timeout: 30_000,
    })
    const pending = tools.getByText('Save the file first. The merge compares the saved file.')
    await expect(pending).toBeVisible()
    await graph.click()
    await page.keyboard.press('Control+z')
    // Behavior uses AnyEdit, so even a fully undone graph needs saving. Inspect the actual history entry.
    const edit = page.getByRole('menuitem', { name: 'Edit', exact: true })
    await edit.click()
    const redo = page.getByRole('menuitem', { name: /^Redo: .*Merge/i })
    await expect(redo).toBeEnabled()
    await redo.click()
    await edit.click()
    await expect(page.getByRole('menuitem', { name: /^Undo: .*Merge/i })).toBeEnabled()
    await page.keyboard.press('Escape')
    await page.keyboard.press('Control+s')
    await expect.poll(() => existsSync(project.path(file)), { timeout: 30_000 }).toBe(true)
    await expect(pending).toBeHidden({ timeout: 30_000 })
    await project.picture(page, 'saved')
    expect(readFileSync(project.path(file)).equals(original)).toBe(false)
    expect(readFileSync(incoming).equals(source)).toBe(true)
    expect(readFileSync(join(project.folder(), 'game', file)).equals(original)).toBe(true)
    expect(problems).toEqual([])
  })
})
