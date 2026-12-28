import { existsSync, readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The lists of the Animation Editor and its Clip tool, on a small character
test.describe('Animation Editor', () => {
  const project = editorProject({
    name: 'havok-anim-editor-ui',
    editor: 'animation',
    files: '../../crates/ed-animation/tests/fixtures/ui_project',
    game: 5,
    enables: { EnableAnimationEditor: true, EnableTimeActEditor: true },
  })

  test('clips are listed, changed, saved and baked', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const models = project.panel(page, 'models')
    const clips = project.panel(page, 'clips')
    const tools = page.locator('[data-panel^="animation/tools"]')
    const clip = (name: string | RegExp) => clips.getByRole('option', { name })
    const undo = () => page.keyboard.press('Control+z')
    const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
    const field = async (name: string, at: number, text: string) => {
      const box = tools.getByRole('textbox', { name, exact: true }).nth(at)
      await box.fill(text)
      await box.press('Enter')
    }

    // A click opens a model
    await expect(clips.getByText('Select a character to list its clips.')).toBeVisible()
    await models.getByRole('textbox').fill('c2050')
    await models.getByRole('option', { name: /c2050/ }).click()
    await expect(clip('a000_003000')).toBeVisible()
    await expect(clips.getByText('3 clips')).toBeVisible()
    await tools.getByRole('navigation').getByRole('button', { name: 'Clip', exact: true }).click()
    await expect(tools.getByText('Select a clip to play and edit it.')).toBeVisible()

    // The Clip tool shows the selected one
    await clip('a000_003001').click()
    await expect(tools.getByText('As in the anibnd')).toBeVisible()
    await expect(tools.getByText('4 frames, 0.10 s at 30 fps')).toBeVisible()
    await field('Frame count', 0, '7')
    await button('Retime to 7 Frames (x0.5)').click()
    await expect(tools.getByText(/^\s*7 frames/)).toBeVisible()
    await expect(tools.getByText('Edited, not saved')).toBeVisible()
    await expect(clip('a000_003001 *')).toBeVisible()
    await project.picture(page, '1-retimed')

    // Its events can follow in the Time Act Editor, but it has none
    await expect(tools.getByText(/timing changed/)).toBeVisible()
    await expect(button('Retime Time Act Events')).toBeDisabled()
    await tools.getByText('4 frames').waitFor({ state: 'hidden' })
    await button('Reverse').click()
    await undo()
    await undo()
    await expect(tools.getByText(/^\s*4 frames/)).toBeVisible()
    await expect(tools.getByText('As in the anibnd')).toBeVisible()

    // Several are picked for the Batch tool
    await clip('a000_000000').click({ modifiers: ['ControlOrMeta'] })
    await expect(clips.getByText('3 clips, 2 picked')).toBeVisible()
    await clip('a000_000000').click()
    await expect(clips.getByText('3 clips', { exact: true })).toBeVisible()

    // A copy, and the categories
    await page.keyboard.press('Control+d')
    const name = page.getByRole('dialog').getByRole('textbox')
    await expect(name).toHaveValue('a000_000001')
    await name.fill('a000_003000')
    await expect(
      page
        .getByRole('dialog')
        .getByText(/already a clip/)
        .first(),
    ).toBeVisible()
    await name.fill('a010_000000')
    await page.getByRole('dialog').getByRole('button', { name: 'Apply', exact: true }).click()
    await expect(clip('a010_000000 (new) *')).toBeVisible()
    await expect(clip('a010_000000 (new) *')).toHaveAttribute('aria-selected', 'true')
    await expect(button('Make Time Act Entry')).toBeVisible()
    await clips.getByRole('button', { name: 'Group by Category' }).click()
    await expect(clip('a010 (1)')).toBeVisible()
    await clip('a000 (3)').click()
    await expect(clip('a000_003000')).toBeHidden()
    await project.picture(page, '2-categories')

    // Other models ask about unsaved work
    await models.getByRole('textbox').fill('c5000')
    await models.getByRole('option', { name: /c5000/ }).click()
    const question = page.getByRole('dialog')
    await expect(question).toContainText('c2050 has edited clips')
    await question.getByRole('button', { name: 'Cancel', exact: true }).click()
    await expect(clip('a010_000000 (new) *')).toBeVisible()

    // Saved work isn't in the anibnd yet
    await page.keyboard.press('Control+s')
    await expect(clip('a010_000000 (new) +')).toBeVisible()
    expect(existsSync(project.path('.smithbox/Animations/c2050/Work.json'))).toBe(true)
    const file = project.path('chr/c2050_b.anibnd.dcx')
    const before = readFileSync(file)
    const bake = async () => {
      await page.getByRole('menuitem', { name: 'File', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Bake Animations' }).click()
    }
    await bake()
    const check = page.getByRole('dialog', { name: 'Check Before Export' })
    await expect(check).toContainText('This new animation has no time act entry yet')
    await project.picture(page, '3-check')
    await check.getByRole('button', { name: 'a010_000000', exact: true }).click()
    await expect(check).toBeHidden()
    expect(readFileSync(file).equals(before)).toBe(true)
    await bake()
    await check.getByRole('button', { name: 'Export Anyway' }).click()
    await expect(clip('a010_000000')).toBeVisible()
    await expect(clip(/new/)).toHaveCount(0)
    expect(readFileSync(file).equals(before)).toBe(false)

    // Its time act is in another editor
    await models.getByRole('textbox').fill('')
    await models
      .getByRole('option', { name: /c5000/ })
      .scrollIntoViewIfNeeded()
      .catch(() => {})
    await models.getByRole('button', { name: 'Go to Open Model' }).click()
    await expect(models.getByRole('option', { name: /c2050/ })).toBeVisible()
    expect(problems).toEqual([])
  })
})
