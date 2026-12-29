import { copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'script-lua-viewport',
  editor: 'lua',
  files: '../../crates/ed-lua/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableLuaEditor: true },
})

// The generated model and idle clip used by the Rust test. The project
// contains no game data and intentionally has no Time Act or FX banks.
test.beforeAll(() => {
  // DS3's vanilla dictionary has no c4300 model. New files are discovered
  // in the mod directory, as they are in an ordinary project.
  const chr = project.path('chr')
  mkdirSync(chr, { recursive: true })
  const root = join(import.meta.dirname, '../../crates')
  copyFileSync(
    join(root, 'ed-model/tests/fixtures/ui_project/game/chr/c1000.chrbnd.dcx'),
    join(chr, 'c4300.chrbnd.dcx'),
  )
  copyFileSync(
    join(root, 'sb-resources/tests/fixtures/animation_data/anibnds/ds3/chr/c5000.anibnd.dcx'),
    join(chr, 'c4300.anibnd.dcx'),
  )
})

const script = `
Goal.Activate = function(self, ai, goal)
    local w = {}
    local f = {}
    local distance = ai:GetDist(TARGET_ENE_0)
    if distance < 4 then
        w[1] = 75
        w[2] = 25
    else
        w[1] = 0
        w[2] = 7
    end
    f[1] = REGIST_FUNC(ai, goal, Act01)
    f[2] = REGIST_FUNC(ai, goal, Act02)
    Common_Battle_Activate(ai, goal, w, f, 5)
end
function Act01(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Attack, 3, 0, TARGET_ENE_0, 2)
end
function Act02(ai, goal)
    goal:AddSubGoal(GOAL_COMMON_Wait, 1)
end
Goal.Interrupt = function(self, ai, goal)
    if ai:IsInterupt(INTERUPT_Damaged) then
        goal:ClearSubGoal()
        goal:AddSubGoal(GOAL_COMMON_Wait, 1)
        return true
    end
    return false
end
`

test('evaluates the edited script, runs it, fires a reaction and enters first person', async ({ page }) => {
  test.setTimeout(540_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.setViewportSize({ width: 1760, height: 1024 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const source = project.panel(page, 'script')
  const view = project.panel(page, 'viewport')
  const tools = page.locator('[data-panel^="lua/tools"]')
  const tool = (name: string) => tools.getByRole('button', { name, exact: true })
  const choose = async (name: string) => {
    await tool(name).click()
  }
  await files.getByRole('treeitem').filter({ hasText: '430000_battle' }).click()
  const editor = source.getByRole('textbox', { name: 'Script' })
  await expect(editor.getByText('AddSubGoal').first()).toBeVisible()
  await source.getByRole('button', { name: 'Edit', exact: true }).click()
  await editor.getByText('AddSubGoal').first().click()
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.insertText(script)
  await source.getByRole('button', { name: 'Read', exact: true }).click()
  await choose('Battle Simulation')
  await expect(tools.getByText('Battle Goal', { exact: true })).toBeVisible()
  await expect(tool('Character')).toContainText('c4300', { timeout: 60_000 })
  const row = tool('Act 1: Act01')
  const distance = tools.getByRole('textbox', { name: 'distance', exact: true })
  await distance.fill('1')
  await distance.press('Enter')
  await expect(row).toContainText('75%')
  await distance.fill('6')
  await distance.press('Enter')
  await expect(row).toContainText('0%')
  const canvas = view.locator('canvas').first()
  await expect(canvas).toBeVisible({ timeout: 120_000 })
  await expect(tools.getByText(/a000_000000/).first()).toBeVisible({ timeout: 120_000 })
  await choose('Target')
  await tools.getByPlaceholder('Filter (chr ID or name)').fill('c4300')
  await tools.getByRole('button', { name: /^c4300\b/ }).click()
  await expect(tool('Target')).toContainText('c4300', { timeout: 60_000 })
  await expect(tools.getByText(/Move the target with the viewport/)).toBeVisible({ timeout: 120_000 })
  // Loading the clip and the first rendered frame can finish at different
  // times. Inspect the right half of the canvas, clear of the help text.
  await expect
    .poll(
      async () => {
        const shot = await canvas.screenshot()
        return page.evaluate(async (data) => {
          const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
          const picture = await createImageBitmap(new Blob([bytes], { type: 'image/png' }))
          const buffer = document.createElement('canvas')
          buffer.width = 192
          buffer.height = 96
          const context = buffer.getContext('2d')!
          context.drawImage(picture, 0, 0, 192, 96)
          picture.close()
          const clear = context.getImageData(188, 92, 1, 1).data
          const area = context.getImageData(96, 30, 90, 61).data
          return area.filter((v, i) => Math.abs(v - clear[i % 4]!) > 6).length
        }, shot.toString('base64'))
      },
      { timeout: 120_000, intervals: [1000, 3000] },
    )
    .toBeGreaterThan(20)
  await project.picture(page, 'situation')
  await choose('Play')
  await expect(tool('Stop')).toBeVisible()
  await choose('Damaged')
  await expect(tools.getByText(/Damaged.*by hand/)).toBeVisible()
  await choose('Stop')
  await project.picture(page, 'interrupt')
  await choose('Viewport Filters')
  await tools.getByText('Blend animations', { exact: true }).click()
  await choose('First Person')
  await expect(tool('Become the Target')).toBeEnabled()
  await choose('Become the Target')
  await expect(tool('Leave First Person')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(tools.getByText(/Paused.*viewport/)).toBeVisible()
  await project.picture(page, 'first-person')
  await choose('Leave First Person')
  await expect(tool('Become the Target')).toBeEnabled()
  expect(errors).toEqual([])
})
