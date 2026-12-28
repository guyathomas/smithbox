import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The other tools of the Animation Editor, on two small characters
test.describe('Animation Editor', () => {
  const project = editorProject({
    name: 'havok-anim-tools-ui',
    editor: 'animation',
    files: '../../crates/ed-animation/tests/fixtures/ui_project',
    game: 5,
    enables: { EnableAnimationEditor: true },
  })

  test('layers, constraints, root motion, poses, transitions, batches and retargeting', async ({ page }) => {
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
    const box = (name: string) => tools.getByRole('textbox', { name, exact: true })
    const type = async (name: string, text: string) => {
      await box(name).fill(text)
      await box(name).press('Enter')
    }
    const choose = async (name: RegExp, option: string | RegExp) => {
      await tools.getByRole('combobox', { name }).click()
      await page.locator('.kit-popup').getByRole('option', { name: option, exact: true }).click()
    }

    await models.getByRole('textbox').fill('c2050')
    await models.getByRole('option', { name: /c2050/ }).click()
    await clips.getByRole('option', { name: 'a000_003001' }).click()
    await tool('Clip')
    await type('Frame count', '31')
    await button(/^Retime to 31 Frames/).click()
    const position = timeline.getByText(/^\s*Frame \d+ \/ \d+/)
    await expect(position).toContainText('Frame 0 / 30')

    // A layer for one bone
    await tool('Bones')
    await tools.getByRole('tree', { name: 'Skeleton' }).getByRole('treeitem').nth(2).click()
    await tool('Layers')
    const layers = tools.getByRole('table', { name: 'Layers of a000_003001' })
    await button('Add').first().click()
    await expect(layers.getByRole('checkbox', { name: /^M / })).toHaveCount(2)
    await type('Name', 'Sway')
    await expect(layers.getByRole('button', { name: 'Sway' })).toHaveAttribute('aria-pressed', 'true')
    await button('Selected').click()
    await expect(tools.getByText('Mask: 1 bones')).toBeVisible()
    await project.picture(page, '1-layers')

    // The bone is held to another one, on a layer of its own
    await tool('Constraints')
    await choose(/^Follow/, 'Master')
    await button('Hold Pelvis to Master over 0–30').click()
    await project.picture(page, '2-constraints')
    await tool('Layers')
    await expect(layers.getByRole('checkbox', { name: /^M / })).toHaveCount(3)

    // Twice as far
    await tool('Root Motion')
    const ground = tools.getByText(/^\s*Along the ground/)
    const travel = async () => Number((await ground.textContent())!.match(/[\d.]+/)![0])
    const before = await travel()
    expect(before).toBeGreaterThan(0)
    await type('Ground', '2')
    await button('Apply').click()
    await expect.poll(travel).toBeCloseTo(before * 2, 2)
    await expect(box('Ground')).toHaveValue('1')
    await project.picture(page, '3-root')

    // A pose is kept and put on another frame
    await tool('Pose Library')
    await type('Pose name', 'Rest')
    await button('Selected Bones').click()
    await expect(button('Rest (1)')).toHaveAttribute('aria-pressed', 'true')
    await timeline.getByRole('button', { name: 'Last frame' }).click()
    await button('Apply Rest at Frame 30').click()
    await project.picture(page, '4-poses')

    // The timeline plays the end of another clip first
    await tool('Transition')
    await choose(/^Lead-in($|:)/, 'a000_000000')
    await type('Lead-in frames', '3')
    await button('Preview from a000_000000').click()
    await expect(button('Stop Preview')).toBeVisible()
    await expect(position).toContainText(/ \/ 3\d/)
    await expect(tools.getByText('the lead-in is frames 0–0, the crossfade frames 1–2.')).toBeVisible()
    await project.picture(page, '5-transition')
    await button('Stop Preview').click()
    await expect(position).toContainText(' / 30')

    // Two clips at once
    await tool('Batch')
    await expect(tools.getByText(/^\s*Ctrl\+click or Shift\+click/)).toBeVisible()
    await clips.getByRole('option', { name: 'a000_003000' }).click({ modifiers: ['ControlOrMeta'] })
    await type('Speed', '2')
    await button('Set Speed x2 on 2 Clips').click()
    await expect(clips.getByRole('option', { name: 'a000_003000' })).toHaveAccessibleName(/\*|\+/)
    await project.picture(page, '6-batch')

    // A clip of another character
    await clips.getByRole('option', { name: 'a000_000000' }).click()
    await tool('Retarget')
    await choose(/^Pick a character/, /^c5000/)
    await expect(tools.getByText(/^\s*\d+ of \d+ bones matched/)).toBeVisible()
    await tools
      .getByRole('checkbox', { name: /^a000_/ })
      .first()
      .check()
    await project.picture(page, '7-retarget')
    await button('Retarget into a000_000000').click()
    await expect(clips.getByRole('option', { name: 'a000_000000' })).toHaveAccessibleName(/\*|\+/)

    await page.keyboard.press('Control+s')
    await expect(clips.getByRole('option', { name: 'a000_000000 +' })).toBeVisible()
    expect(problems).toEqual([])
  })
})
