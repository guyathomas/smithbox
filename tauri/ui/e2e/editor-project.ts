import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { startHeadless } from './headless'

/** A reviewed write has to run in the editor again, using the same inputs and all its preconditions. */
export async function approveRetry(page: Page, file: string) {
  const check = page.getByRole('dialog', { name: 'Game File Check' })
  await expect(check).toContainText(file, { timeout: 30_000 })
  await check.getByRole('button', { name: 'Approve Retry', exact: true }).click()
  const notice = check.getByRole('status').filter({ hasText: 'Run the original tool action again' })
  await expect(notice).toContainText(file)
  await check.getByRole('button', { name: 'Close', exact: true }).last().click()
  await expect(check).toBeHidden()
}

export interface EditorProject {
  /** The name of the test. */
  name: string
  /** `gparam`, as in the ids of its panels. */
  editor: string
  /** What the ids of its panels begin with, if that isn't the editor. */
  panels?: string
  /** The folder with `project` and `game`, from here. */
  files: string
  /** `ProjectType` in Rust. */
  game: number
  /** Which editors it has. */
  enables: Record<string, boolean>
}

const guid = '5b1f3f52-7c0c-4f0e-9d0b-6c1f9f1f2a77'

/** A program of its own for the tests of a file, with a project that has files for the editor: the others have none. */
export function editorProject({ name, editor, panels = editor, files, game, enables }: EditorProject) {
  let folder: string
  let server: ReturnType<typeof startHeadless> | undefined

  async function start(): Promise<string> {
    // Reopening a saved project must read it from disk, with no cached documents or undo history.
    await server?.stop()
    server = startHeadless(join(folder, 'data'))
    return server.address
  }

  test.beforeAll(() => {
    folder = mkdtempSync(join(tmpdir(), `${name}-`))
    cpSync(join(import.meta.dirname, files), folder, { recursive: true })
    for (const path of ['data/Projects', 'game', 'project']) mkdirSync(join(folder, path), { recursive: true })
    const project = {
      ProjectGUID: guid,
      ProjectName: 'Weather',
      ProjectType: game,
      ProjectPath: join(folder, 'project'),
      DataPath: join(folder, 'game'),
      ...enables,
    }
    writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
  })

  test.afterAll(async () => {
    await server?.stop()
    if (folder) rmSync(folder, { recursive: true, force: true })
  })

  const panel = (page: Page, list: string) => page.locator(`[data-panel="${panels}/${list}@0"]`)
  return {
    /** Shows the editor with the project. */
    async open(page: Page) {
      await page.goto(await start())
      await page.getByText('Weather').first().dblclick()
      // The uncategorized Project Editor is always present and has no draggable rail ID.
      const button =
        editor === 'project'
          ? page.getByRole('button', { name: 'Project Editor', exact: true })
          : page.locator(`[data-rail=${editor}]`)
      await button.click({ timeout: 60_000 })
    },
    folder: () => folder,
    /** Where a file of the project is. */
    path: (file: string) => join(folder, 'project', file),
    panel,
    row: (page: Page, list: string, text: string) => panel(page, list).getByRole('option').filter({ hasText: text }),
    /** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test <name of the test>`. */
    async picture(page: Page, picture: string) {
      if (process.env.SCREENSHOTS)
        await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}-${picture}.png`) })
    },
  }
}
