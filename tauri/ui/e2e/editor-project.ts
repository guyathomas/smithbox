import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test, type Page } from '@playwright/test'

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
  let program: ChildProcess | undefined

  async function start(): Promise<string> {
    const args = ['run', '--locked', '-p', 'headless', '--', '--port', '0', '--ui', 'dist-e2e', '--demo', '--data']
    const started = spawn('cargo', [...args, join(folder, 'data')], { stdio: ['ignore', 'pipe', 'inherit'] })
    program = started
    return new Promise((resolve, reject) => {
      started.on('exit', (code) => reject(new Error(`headless ended with ${code}`)))
      started.stdout.on('data', (data: Buffer) => {
        const found = /http:\/\/\S+/.exec(String(data))
        if (found) resolve(found[0])
      })
    })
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
    const old = program
    if (old && old.exitCode === null) {
      await new Promise((resolve) => {
        old.on('exit', resolve)
        old.kill()
      })
    }
    if (folder) rmSync(folder, { recursive: true, force: true })
  })

  const panel = (page: Page, list: string) => page.locator(`[data-panel="${panels}/${list}@0"]`)
  return {
    /** Shows the editor with the project. */
    async open(page: Page) {
      await page.goto(await start())
      await page.getByText('Weather').first().dblclick()
      await page.locator(`[data-rail=${editor}]`).click({ timeout: 60_000 })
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
