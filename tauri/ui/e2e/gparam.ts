import { spawn, type ChildProcess } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test, type Page } from '@playwright/test'

// The files are made by crates/ed-gparam/tests/ui.rs
const files = join(import.meta.dirname, '../../crates/ed-gparam/tests/fixtures/ui_project')
const guid = '5b1f3f52-7c0c-4f0e-9d0b-6c1f9f1f2a77'

/** A program of its own for the tests of a file, with a project that has GPARAM files: the others have none. */
export function gparamProject(name: string) {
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
    cpSync(files, folder, { recursive: true })
    mkdirSync(join(folder, 'data/Projects'), { recursive: true })
    const project = {
      ProjectGUID: guid,
      ProjectName: 'Weather',
      ProjectType: 7,
      ProjectPath: join(folder, 'project'),
      DataPath: join(folder, 'game'),
      EnableGparamEditor: true,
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

  const panel = (page: Page, list: string) => page.locator(`[data-panel="gparam/${list}@0"]`)
  return {
    /** Shows the editor with the project. */
    async open(page: Page) {
      await page.goto(await start())
      await page.getByText('Weather').first().dblclick()
      await page.locator('[data-rail=gparam]').click({ timeout: 60_000 })
    },
    folder: () => folder,
    /** Where a file of the project is. */
    path: (file: string) => join(folder, 'project/param/drawparam', file),
    panel,
    row: (page: Page, list: string, text: string) => panel(page, list).getByRole('option').filter({ hasText: text }),
    /** A picture for a person to look at: `SCREENSHOTS=<folder> pnpm playwright test <name of the test>`. */
    async picture(page: Page, picture: string) {
      if (process.env.SCREENSHOTS)
        await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}-${picture}.png`) })
    },
  }
}
