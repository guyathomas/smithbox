import { mkdirSync, statSync } from 'node:fs'
import { dirname } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// A clip goes to an FBX file and comes back, and one goes to a character with another skeleton
test.describe('Animation Editor', () => {
  const project = editorProject({
    name: 'havok-anim-fbx',
    editor: 'animation',
    files: '../../crates/ed-animation/tests/fixtures/ui_project',
    game: 5,
    enables: { EnableAnimationEditor: true },
  })

  test('FBX files', async ({ page }) => {
    test.setTimeout(180_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const models = project.panel(page, 'models')
    const clips = project.panel(page, 'clips')
    const tools = page.locator('[data-panel^="animation/tools"]')
    const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
    const said = tools.getByRole('status')
    const edited = (name: string) =>
      expect(clips.getByRole('option', { name })).toHaveAccessibleName(new RegExp(`${name}.*(\\*|\\+)`))
    const character = async (name: string) => {
      await models.getByRole('textbox').fill(name)
      await models.getByRole('option', { name: new RegExp(name) }).click()
    }
    // What the next dialog of the system gives
    const answer = async (path: string) => {
      const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [path] }] }
      await page.request.post(new URL('/api/call', page.url()).href, { data })
    }

    await character('c2050')
    await clips.getByRole('option', { name: 'a000_003001' }).click()
    await tools.getByRole('navigation').getByRole('button', { name: 'FBX', exact: true }).click()

    const path = project.path('fbx/walk.fbx')
    mkdirSync(dirname(path), { recursive: true })
    await answer(path)
    await button('Export a000_003001 to FBX...').click()
    await expect(said).toContainText('Exported a000_003001 to walk.fbx: 3 bones')
    expect(statSync(path).size).toBeGreaterThan(1000)

    await answer(path)
    await button('Open FBX File...').click()
    await expect(tools.getByText("2 of the clip's 2 tracks match a bone of the file by name.")).toBeVisible()
    await project.picture(page, '1-opened')
    await button('Replace a000_003001').click()
    await expect(said).toContainText('Imported a000_003001 from walk.fbx into a000_003001: 2 of 2 tracks matched')
    await edited('a000_003001')
    await button('Reimport from walk.fbx').click()
    await expect(said).toContainText('Root motion from the RootMotion node.')

    const name = tools.getByRole('textbox', { name: 'New ID', exact: true })
    await name.fill('a000_003009')
    await name.press('Enter')
    await button('Import as a000_003009').click()
    await expect(clips.getByRole('option', { name: 'a000_003009' })).toBeVisible()
    await page.keyboard.press('Control+s')
    await expect(clips.getByRole('option', { name: 'a000_003009 (new) +' })).toBeVisible()

    // The bones of the other character are matched to those of the file
    await character('c5000')
    await expect(clips.getByRole('option')).toHaveCount(1)
    await clips.getByRole('option').click()
    await tools.getByRole('combobox', { name: /^Skeleton/ }).click()
    await page.locator('.kit-popup').getByRole('option', { name: 'Another Skeleton (Retarget)' }).click()
    await expect(tools.getByText(/^\s*The file's skeleton: 3 joints/)).toBeVisible()
    await expect(tools.getByText(/^\s*\d+ of 2 bones matched/)).toBeVisible()
    await project.picture(page, '2-retarget')
    await button(/^Replace a/).click()
    await expect(said).toContainText('Retargeted: ')
    expect(problems).toEqual([])
  })
})
