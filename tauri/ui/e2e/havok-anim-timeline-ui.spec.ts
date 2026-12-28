import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The timeline, the curves and the Bones tool of the Animation Editor, on a small character
test.describe('Animation Editor', () => {
  const project = editorProject({
    name: 'havok-anim-timeline-ui',
    editor: 'animation',
    files: '../../crates/ed-animation/tests/fixtures/ui_project',
    game: 5,
    enables: { EnableAnimationEditor: true },
  })

  test('bones are keyed, and their keys moved in the timeline and the curves', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const models = project.panel(page, 'models')
    const clips = project.panel(page, 'clips')
    const timeline = project.panel(page, 'timeline')
    const tools = page.locator('[data-panel^="animation/tools"]')
    const tool = (name: string) => tools.getByRole('navigation').getByRole('button', { name, exact: true }).click()
    const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
    const key = (frame: number) => button(String(frame))
    const type = async (name: string, text: string) => {
      const box = tools.getByRole('textbox', { name, exact: true }).first()
      await box.fill(text)
      await box.press('Enter')
    }

    // The events of the time act are under the keys
    await models.getByRole('textbox').fill('c2050')
    await models.getByRole('option', { name: /c2050/ }).click()
    await expect(timeline.getByText('Select a clip to play and edit it.')).toBeVisible()
    await clips.getByRole('option', { name: 'a000_000000' }).click()
    await expect(timeline.getByText(/^\s*Frame 0 \/ 3/)).toBeVisible()
    await project.picture(page, '1-events')

    // A longer one
    await clips.getByRole('option', { name: 'a000_003001' }).click()
    await tool('Clip')
    await type('Frame count', '31')
    await button(/^Retime to 31 Frames/).click()
    const position = timeline.getByText(/^\s*Frame \d+ \/ 30/)
    await expect(position).toContainText('Frame 0 / 30')

    // Keys at both ends and one between them
    await tool('Bones')
    const tree = tools.getByRole('tree', { name: 'Skeleton' })
    await tree.getByRole('treeitem').nth(1).click()
    await expect(tools.getByText('No keys on this bone.')).toBeVisible()
    await button('Add Zero Key at Frame 0').click()
    await expect(key(0)).toBeVisible()
    await timeline.getByRole('button', { name: 'Last frame' }).click()
    await button('Add Zero Key at Frame 30').click()
    await expect(key(30)).toBeVisible()
    const track = (await timeline.getByRole('application').boundingBox())!
    const ruler = async (part: number) => {
      const gutter = 9 * 16
      await page.mouse.click(track.x + gutter + (track.width - gutter) * part, track.y + 10)
    }
    await ruler(0.5)
    await expect(position).toContainText(/Frame 1[456] \/ 30/)
    const middle = Number((await position.textContent())!.match(/\d+/)![0])
    await type('Turn (deg) X', '40')
    await button(`Key at Frame ${middle}`).click()
    await expect(key(middle)).toBeVisible()
    await expect(tools.getByText('40.0°')).toBeVisible()
    await expect(tools.getByRole('textbox', { name: 'Turn (deg) X' })).toHaveValue('40')
    await project.picture(page, '2-keys')

    // The curve goes through the key
    await timeline.getByRole('button', { name: 'Curves', exact: true }).click()
    const handle = timeline.locator(`[data-handle="0/${middle}"]`)
    await expect(handle).toBeVisible()
    await project.picture(page, '3-curves')
    const at = (await handle.boundingBox())!
    const [x, y] = [at.x + at.width / 2, at.y + at.height / 2]
    await page.mouse.move(x, y)
    await page.mouse.down()
    await page.mouse.move(x, y + 12, { steps: 4 })
    await page.mouse.up()
    await expect(tools.getByText('40.0°')).toBeHidden()
    await page.keyboard.press('Control+z')
    await expect(tools.getByText('40.0°')).toBeVisible()

    // Copied and pasted at the playhead, then all are deleted
    await timeline.getByRole('button', { name: 'Curves', exact: true }).click()
    await expect(handle).toBeHidden()
    await timeline.getByRole('application').focus()
    await page.keyboard.press('Control+a')
    await expect(timeline.getByText('3 keys selected')).toBeVisible()
    await page.keyboard.press('Delete')
    await expect(tools.getByText('No keys on this bone.')).toBeVisible()
    await page.keyboard.press('Control+z')
    await expect(key(middle)).toBeVisible()

    // It plays, and goes round
    await timeline.getByRole('button', { name: 'Play' }).click()
    await expect(position).not.toContainText(`Frame ${middle} /`)
    await timeline.getByRole('button', { name: 'Pause' }).click()

    // Several bones, and the root motion
    await tree
      .getByRole('treeitem')
      .nth(2)
      .click({ modifiers: ['ControlOrMeta'] })
    await expect(tools.getByText(/^\s*2 bones selected/)).toBeVisible()
    await tools.getByRole('button', { name: 'Reset to Defaults' }).click()
    await tree.getByRole('treeitem').first().click()
    await expect(tools.getByRole('heading', { name: 'Root Motion', exact: true })).toBeVisible()
    await expect(tools.getByRole('textbox', { name: 'Turn (deg)', exact: true })).toBeVisible()
    await project.picture(page, '4-root')

    await page.keyboard.press('Control+s')
    await expect(clips.getByRole('option', { name: 'a000_003001 +' })).toBeVisible()
    expect(problems).toEqual([])
  })
})
