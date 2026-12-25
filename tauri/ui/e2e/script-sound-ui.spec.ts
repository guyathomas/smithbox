import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Sound Editor. The files are made by crates/ed-sound/tests/ui.rs. Nothing is heard: the
// machines that run this have neither vgmstream nor a sound card
const project = editorProject({
  name: 'script-sound-ui',
  editor: 'sound',
  files: '../../crates/ed-sound/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableSoundEditor: true },
})

test('from a bank to the saved sound', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 960 })
  await project.open(page)
  const [banks, sounds, player, properties] = ['banks', 'sounds', 'player', 'properties'].map((id) =>
    project.panel(page, id),
  )
  const tools = page.locator('[data-panel^="sound/tools"]')
  const bank = (name: string) => banks!.getByRole('treeitem').filter({ hasText: name })
  const row = (text: string) => project.row(page, 'sounds', text)
  await expect(sounds!.getByText('Select a bank.')).toBeVisible({ timeout: 30_000 })

  // A bank for a character, found by the character's name
  await banks!.getByRole('textbox').fill('My Boss')
  await bank('cs_c3250').click()
  await expect(row('c325008100_01')).toContainText('Loud Roar')
  await row('c325008100_01').click()
  await expect(properties!.getByText('Media ID')).toBeVisible()
  await project.picture(page, '1-sounds')

  // Its events, and from one to a sound that it plays
  await sounds!.getByRole('tab', { name: /^Events/ }).click()
  await row('Play_c325008100').click()
  await expect(properties!.getByText('Can Play')).toBeVisible()
  await project.picture(page, '2-events')
  await properties!.getByRole('button', { name: /c325008100_01/ }).click()
  await expect(row('c325008100_01')).toHaveAttribute('aria-selected', 'true')

  // The name that params and animations show too
  const alias = properties!.getByRole('textbox', { name: 'Alias' })
  await expect(alias).toHaveValue('Loud Roar')
  await alias.fill('Quiet Roar')
  await page.keyboard.press('Enter')
  await expect(row('c325008100_01')).toContainText('Quiet Roar')
  const names = () => readFileSync(project.path('.smithbox/Assets/Aliases/Sounds.json'), 'utf8')
  await expect.poll(names).toContain('Quiet Roar')

  // The game's own sound again, in every bank that has it
  await row('c325008100_01').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Revert to Vanilla' }).click()
  await expect(player!.getByText(/^1 replaced sounds, \d+ files/)).toBeVisible()
  await expect(row('c325008100_01')).toContainText('*')
  await expect(player!.getByRole('button', { name: 'Save' })).toBeInViewport()
  await project.picture(page, '3-reverted')
  await page.keyboard.press('Control+z')
  await expect(player!.getByText(/replaced sounds/)).toBeHidden()
  await page.keyboard.press('Control+y')
  await expect(player!.getByText(/replaced sounds/)).toBeVisible()
  const saved = () => readFileSync(project.path('sd/cs_c3250.bnk')).toString('base64')
  const before = saved()
  await player!.getByRole('button', { name: 'Save' }).click()
  await expect(player!.getByText(/replaced sounds/)).toBeHidden()
  expect(saved()).not.toBe(before)
  await expect(row('c325008100_01')).toHaveAttribute('aria-selected', 'true')
  await expect(row('c325008100_01')).not.toContainText('*')

  // In every bank, without opening them
  await tools.getByRole('textbox', { name: 'Find' }).fill('806100')
  await expect(tools.getByText('Results (2)')).toBeVisible()
  await tools.getByRole('button', { name: 'Play_s000806100' }).first().click()
  await expect(row('Play_s000806100')).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, '4-search')
  expect(problems).toEqual([])
})
