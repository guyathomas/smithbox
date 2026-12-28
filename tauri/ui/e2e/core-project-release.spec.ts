import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'core-project-release',
  editor: 'project',
  files: '../../crates/ed-project/tests/fixtures/project_ui',
  game: 7,
  enables: {},
})

test('a release contains the reviewed files, keeps settings and guards replacements', async ({ page }) => {
  test.setTimeout(120_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  const source = project.path('notes.txt')
  const settings = project.path('.smithbox/Project/Release.json')
  const zip = join(project.folder(), 'Travel.zip')
  mkdirSync(dirname(settings), { recursive: true })
  writeFileSync(settings, JSON.stringify({ OutputFolder: source, ArchiveName: 'Working copy', FutureOption: 22 }))
  writeFileSync(source, 'A short note.\n')
  writeFileSync(project.path('draft.bin'), 'not for release')
  writeFileSync(project.path('earlier.zip'), 'an older archive')
  writeFileSync(join(project.folder(), 'game', 'vanilla.txt'), 'only in the game')
  // A row in the project list need not be an open editing session.
  const guid = '51451a71-a6ac-439b-b968-1274659bdbad'
  const other = join(project.folder(), 'second')
  mkdirSync(other)
  writeFileSync(join(other, 'only-second.txt'), 'Saved in the second project.')
  writeFileSync(
    join(project.folder(), 'data', 'Projects', guid + '.json'),
    JSON.stringify({
      ProjectGUID: guid,
      ProjectName: 'Night',
      ProjectType: 7,
      ProjectPath: other,
      DataPath: join(project.folder(), 'game'),
    }),
  )
  await project.open(page)
  const openRelease = () => page.getByRole('tab').filter({ hasText: 'Release' }).click()
  await openRelease()
  const panel = project.panel(page, 'release')
  const button = (name: string) => panel.getByRole('button', { name, exact: true })
  const field = (name: string) => panel.getByRole('textbox', { name, exact: true })
  const set = async (name: string, value: string) => {
    const input = field(name)
    await input.fill(value)
    await input.press('Tab')
  }
  const create = button('Create Release ZIP')
  await expect(field('Output Folder')).toHaveValue(source, { timeout: 60_000 })
  await expect(panel.getByText('Choose a folder for the release output')).toBeVisible()
  await expect(field('Archive Name')).toHaveValue('Working copy')
  await expect(create).toHaveCount(0)
  await set('Output Folder', '')
  await expect(create).toBeEnabled({ timeout: 60_000 })
  await set('Archive Name', 'Travel.zip')
  await set('Folder in ZIP', 'Mods/Travel')
  await set('Extra Exclusions', '*.bin')
  await expect(panel.getByText(/^1 files .*included/)).toBeVisible()
  await expect(create).toBeEnabled()
  expect(JSON.parse(readFileSync(settings, 'utf8'))).toMatchObject({
    OutputFolder: '',
    FutureOption: 22,
    ArchiveName: 'Travel.zip',
    RootFolder: 'Mods/Travel',
    ExcludePatterns: ['*.bin'],
  })
  await project.picture(page, '1-review')

  // A write between reviewing the list and creating the archive invalidates that list.
  writeFileSync(source, 'New contents after the review.\n')
  await create.click()
  await expect(panel.getByText(/The project changed since/)).toBeVisible()
  await expect(create).toBeDisabled()
  expect(existsSync(zip)).toBe(false)
  await button('Refresh').click()
  await expect(create).toBeEnabled()
  await create.click()
  const created = panel.getByRole('status').filter({ hasText: 'Created a release' })
  await expect(created).toContainText('Travel.zip')
  const original = readFileSync(zip)
  expect(original.readUInt32LE(0)).toBe(0x04034b50)
  expect(original.subarray(30, 30 + original.readUInt16LE(26)).toString()).toBe('Mods/Travel/notes.txt')
  for (const excluded of ['draft.bin', 'earlier.zip', 'vanilla.txt', '.smithbox']) {
    expect(original.includes(excluded)).toBe(false)
  }
  await expect(created).toContainText('(' + original.length + ' B)')
  await project.picture(page, '2-created')

  // A cancelled replacement keeps the old ZIP even with new source data.
  writeFileSync(source, 'Revised again.\n')
  await button('Refresh').click()
  await expect(field('Folder in ZIP')).toHaveValue('Mods/Travel')
  await expect(field('Extra Exclusions')).toHaveValue('*.bin')
  await create.click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('Replace it?')
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  expect(readFileSync(zip).equals(original)).toBe(true)
  await create.click()
  await dialog.getByRole('button', { name: 'Create Release ZIP' }).click()
  await expect(created).toContainText('Travel.zip')
  expect(readFileSync(zip).equals(original)).toBe(false)

  // One click selects a closed project. The open editor still belongs to Weather.
  const saved = readFileSync(settings, 'utf8')
  const previousZip = readFileSync(zip)
  await page.getByRole('tab').filter({ hasText: 'Projects' }).click()
  await page.locator(`button[data-guid="${guid}"]`).click()
  await openRelease()
  await expect(panel.getByText('Night', { exact: true })).toBeVisible()
  await expect(panel.getByText(other, { exact: true })).toBeVisible()
  await expect(field('Archive Name')).toHaveValue('')
  await set('Archive Name', 'Other')
  await expect(create).toBeEnabled()
  await create.click()
  await expect(created).toContainText('Other.zip')
  const second = readFileSync(join(project.folder(), 'Other.zip'))
  expect(second.includes('only-second.txt')).toBe(true)
  expect(second.includes('notes.txt')).toBe(false)
  expect(readFileSync(settings, 'utf8')).toBe(saved)
  expect(readFileSync(zip).equals(previousZip)).toBe(true)
  expect(errors).toEqual([])
})
