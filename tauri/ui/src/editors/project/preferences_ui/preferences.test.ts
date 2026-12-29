import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { fit, parse, setTexts, startKit, type Colors } from '$lib/kit'
import { themes } from '$lib/kit/gallery/assets'
import { shell, startShell } from '$lib/shell'
import { fakeProgram, type FakeProgram } from '$lib/shell/testing'
import type { McpStatus } from '../../../bindings/sb-servers/mcp_host'
import type { Settings } from '../../../bindings/sb-settings/settings'
import { CUSTOM, memoryLimits } from './memory'
import Preferences from './Preferences.svelte'
import { newSettings, texts } from '$lib/settings/testing'

type Preset = Settings['Viewport_Filter_Preset_2']

let program: FakeProgram
let theme: { name: string; colors: Colors }
/** Whether the program doesn't take changes. */
let refuse: boolean
/** What the next dialog gives. */
let picked: string | null
let mcp: McpStatus
let soapstone: { enabled: boolean; running: boolean; port: number; error: string | null }
let stops: (() => void)[] = []

async function start(prepare: () => void = () => {}) {
  soapstone = { enabled: false, running: false, port: 22720, error: null }
  refuse = false
  mcp = { running: false, url: 'http://127.0.0.1:22730/mcp', error: null, bridge: null, groups: [] }
  theme = { name: '', colors: { ...themes['Dark']! } }
  const changed = (keys: string[]) => program.mock.emit({ kind: 'settings-changed', keys })
  program = fakeProgram({
    'settings/get': ({ keys }) =>
      keys ? Object.fromEntries(keys.map((key) => [key, program.settings[key]])) : structuredClone(program.settings),
    'settings/set': ({ values }) => {
      if (refuse) throw new ApiError({ code: 'Invalid', message: 'Not now.', details: null })
      Object.assign(program.settings, values)
      changed(Object.keys(values))
      return null
    },
    'settings/localization': () => ({ language: 'English', texts }),
    'settings/languages': () => ({
      selected: 'English',
      languages: [
        { name: 'English', key: 'LANG_English' },
        { name: 'Deutsch', key: 'Deutsch' },
      ],
    }),
    'settings/select-language': () => null,
    'settings/theme': () => theme,
    'settings/themes': () => ({ folder: '/themes', names: ['Dark', 'Mine'] }),
    'settings/select-theme': (name) => {
      theme = { ...theme, name }
      changed([])
      return null
    },
    'settings/set-theme-color': ({ name, color }) => {
      theme = { name: '', colors: { ...theme.colors, [name]: color } }
      changed([])
      return null
    },
    'settings/export-theme': ({ name, overwrite }) => {
      if (name.includes('/')) throw new ApiError({ code: 'Invalid', message: 'Not a file name.', details: null })
      if (!overwrite && name === 'Mine') {
        throw new ApiError({ code: 'Conflict', message: 'There is a theme with this name.', details: null })
      }
      return null
    },
    'settings/cores': () => 12,
    'platform/pick-folder': () => picked,
    'settings/param-choices': () => ({
      annotationLanguages: [{ name: 'English', key: 'English' }],
      importLanguages: [{ name: 'English', key: 'English' }],
      reloaderVersions: ['1.16.0', '1.16.1'],
    }),
    'settings/reload-param-meta': () => null,
    'mcp/status': () => mcp,
    'soapstone/status': () => soapstone,
    'soapstone/enable': (on) => {
      soapstone = { ...soapstone, enabled: on, running: on, error: null }
      return null
    },
  })
  program.settings = newSettings() as unknown as Record<string, unknown>
  prepare()
  const kit = await startKit()
  setTexts(texts)
  stops = [kit.stop, await startShell()]
  const { container, unmount } = await render(Preferences)
  Object.assign((container as HTMLElement).style, { display: 'flex', width: '1000px', height: '700px' })
  stops.push(() => void unmount())
  await expect.element(page.getByRole('tab', { name: 'System' })).toBeVisible()
}

beforeEach(async () => {
  await page.viewport(1000, 700)
})
afterEach(() => {
  stops
    .splice(0)
    .reverse()
    .forEach((stop) => stop())
})

const tab = (name: string) => page.getByRole('tab', { name, exact: true })
const search = (text: string) => page.getByRole('textbox', { name: texts.PREF_Search_Filter_Hint! }).fill(text)
const calls = (name: string) => program.mock.calls.filter((call) => call.name === name).map((call) => call.args)
const changes = () => calls('settings/set').map((args) => (args as { values: unknown }).values)
const field = (key: string) => page.getByRole('textbox', { name: texts[key]!, exact: true })
/** Its name ends with what is chosen. */
const list = (key: string) => page.getByRole('combobox', { name: `${texts[key]!}: `, exact: false })
const chosen = (key: string, text: string) =>
  page.getByRole('combobox', { name: `${texts[key]!}: ${text}`, exact: true })
const checkbox = (key: string) => page.getByRole('checkbox', { name: texts[key]!, exact: true })

test('a checkbox changes its setting at once', async () => {
  await start()
  const asserts = checkbox('PREF_System_Ignore_Read_Asserts')
  await expect.element(asserts).not.toBeChecked()
  await asserts.click()
  await expect.element(asserts).toBeChecked()
  expect(changes()).toEqual([{ System_Ignore_Read_Asserts: true }])
})

test('the tabs of editors are there while the project has them loaded', async () => {
  await start()
  await expect.element(tab('Interface')).toBeVisible()
  await expect.element(tab('Param Editor')).not.toBeInTheDocument()
  program.addProject('Mine', ['param'])
  program.changed()
  await expect.element(tab('Param Editor')).toBeVisible()
  await expect.element(tab('Map Editor')).not.toBeInTheDocument()
})

test('a setting of other games is left out', async () => {
  await start(() => program.addProject('Mine', ['param']))
  await tab('Param Editor').click()
  await expect.element(checkbox('PREF_ParamEditor_Stripped_Row_Name_Load_ER')).toBeInTheDocument()
  await expect.element(checkbox('PREF_ParamEditor_Loose_Param_Mode_DS3')).not.toBeInTheDocument()
})

test('compression choices follow the game and preserve the saved codes when a project changes', async () => {
  await start(() => {
    program.addProject('Mine', ['param'])
    program.settings.ParamEditor_CompressionOverride = 5
  })
  await tab('Param Editor').click()
  const key = 'PREF_ParamEditor_CompressionOverride'
  const option = (name: string) => page.getByRole('option', { name, exact: true })
  const setGame = (gameFolder: string) => {
    shell.projects = shell.projects.map((project) => ({ ...project, gameFolder }))
  }
  await chosen(key, 'ZSTD [ER:SOTE]').click()
  await expect.element(option('KRAK')).toBeInTheDocument()
  await expect.element(option('KRAK-MAX')).not.toBeInTheDocument()
  await userEvent.keyboard('{Escape}')
  setGame('DS3')
  await expect.element(page.getByText(/PREF_Choice_Unsupported_Game|cannot read ZSTD/)).toBeVisible()
  expect(program.settings.ParamEditor_CompressionOverride).toBe(5)
  await chosen(key, 'ZSTD [ER:SOTE]').click()
  await expect.element(option('ZSTD [ER:SOTE]')).not.toBeInTheDocument()
  await expect.element(option('KRAK')).not.toBeInTheDocument()
  await expect.element(option('KRAK-MAX')).not.toBeInTheDocument()
  await option('DEFLATE (10000.44.9) [BB/DS3]').click()
  await vi.waitFor(() => expect(program.settings.ParamEditor_CompressionOverride).toBe(8))
  await expect.element(page.getByText(/PREF_Choice_Unsupported_Game|cannot read ZSTD/)).not.toBeInTheDocument()
  setGame('AC6')
  await list(key).click()
  await option('KRAK-MAX').click()
  await vi.waitFor(() => expect(program.settings.ParamEditor_CompressionOverride).toBe(13))
})

test('the search looks at names and explanations, and opens the sections', async () => {
  await start()
  const section = page.getByRole('button', { name: texts.PREF_Category_Loggers!, exact: true })
  await section.click()
  await expect.element(checkbox('PREF_Logger_Enable_Action_Log')).not.toBeInTheDocument()
  await search('EVENT LOG')
  await expect.element(checkbox('PREF_Logger_Enable_Action_Log')).toBeVisible()
  await expect.element(checkbox('PREF_System_Ignore_Read_Asserts')).not.toBeInTheDocument()
  await search('no setting is called this')
  await expect.element(page.getByText(texts.KIT_No_Matches!)).toBeVisible()
  await search('')
  await expect.element(checkbox('PREF_System_Ignore_Read_Asserts')).toBeVisible()
  await expect.element(checkbox('PREF_Logger_Enable_Action_Log')).not.toBeInTheDocument()
})

test('a number is kept within what it may be, and Escape gives it up', async () => {
  await start()
  const port = field('PREF_Mcp_Port')
  await port.fill('99999')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(changes()).toEqual([{ Mcp_Port: 65535 }]))
  await expect.element(port).toHaveValue('65535')

  await port.fill('12')
  await userEvent.keyboard('{Escape}')
  await expect.element(port).toHaveValue('65535')
  await port.fill('many')
  await userEvent.tab()
  await expect.element(page.getByText(texts.PROPS_Invalid_Number!.replace('{0}', 'many'))).toBeVisible()
  expect(changes()).toHaveLength(1)
})

test('the MCP server tells by itself how it is, and what assistants need can be copied', async () => {
  await start()
  const button = (key: string) => page.getByRole('button', { name: texts[key]!, exact: true })
  const status = page.getByRole('status').filter({ hasText: /./ })
  await expect.element(status).toHaveTextContent(texts.PREF_Mcp_Status_Stopped!)
  await expect.element(button('PREF_Mcp_Copy_Stdio_Config')).not.toBeInTheDocument()

  // Why it doesn't run is only of interest when it should
  mcp = { ...mcp, error: 'The port is taken.' }
  await vi.waitFor(() => expect(calls('mcp/status').length).toBeGreaterThan(2), 5000)
  await expect.element(status).toHaveTextContent(texts.PREF_Mcp_Status_Stopped!)
  await checkbox('PREF_Mcp_Enable_Server').click()
  await expect.element(status).toHaveTextContent('The port is taken.')

  mcp = { ...mcp, running: true, error: null, bridge: 'C:\\Smithbox\\Smithbox.Mcp.exe' }
  await expect.element(status, { timeout: 5000 }).toHaveTextContent(`Running at ${mcp.url}`)
  await button('PREF_Mcp_Copy_Url').click()
  await button('PREF_Mcp_Copy_Stdio_Config').click()
  await vi.waitFor(() => expect(calls('platform/write-clipboard')).toHaveLength(2))
  const [address, setup] = calls('platform/write-clipboard') as [string, string]
  expect(address).toBe(mcp.url)
  expect(JSON.parse(setup)).toEqual({
    mcpServers: { smithbox: { command: mcp.bridge, args: ['--port', String(program.settings.Mcp_Port)] } },
  })
})

test('Ctrl and an arrow key count from what was typed', async () => {
  await start()
  await field('PREF_Mcp_Port').fill('7000')
  await userEvent.keyboard('{ControlOrMeta>}{ArrowUp}{ArrowUp}{/ControlOrMeta}')
  await vi.waitFor(() => expect(program.settings.Mcp_Port).toBe(7002))
  expect(changes()[0]).toEqual({ Mcp_Port: 7000 })
})

test('what the program refuses is taken back', async () => {
  await start()
  refuse = true
  const asserts = checkbox('PREF_System_Ignore_Read_Asserts')
  await asserts.click()
  await vi.waitFor(() => expect(changes()).toHaveLength(1))
  await expect.element(asserts).not.toBeChecked()
  await page.getByRole('textbox', { name: texts.PREF_Mcp_Port!, exact: true }).fill('5')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('Not now.')).toBeVisible()
})

test('an answer from before the last change doesn’t take it back', async () => {
  const waiting: (() => void)[] = []
  await start()
  program.mock.use({
    'settings/get': async ({ keys }) => {
      const answer = structuredClone(program.settings)
      if (!keys) await new Promise<void>((resolve) => waiting.push(resolve))
      return answer
    },
  })
  const port = field('PREF_Mcp_Port')
  await port.click()
  const up = () => userEvent.keyboard('{ControlOrMeta>}{ArrowUp}{/ControlOrMeta}')
  await up()
  await vi.waitFor(() => expect(waiting.length).toBeGreaterThan(0))
  await up()
  await vi.waitFor(() => expect(program.settings.Mcp_Port).toBe(22732))
  // Some of these are from before the second change
  waiting.splice(0).forEach((resolve) => resolve())
  await new Promise((resolve) => setTimeout(resolve, 30))
  expect((port.element() as HTMLInputElement).value).toBe('22732')
  await up()
  await vi.waitFor(() => expect(program.settings.Mcp_Port).toBe(22733))
  // What is changed elsewhere afterwards is shown
  await userEvent.keyboard('{Tab}')
  program.settings.Mcp_Port = 5
  program.mock.emit({ kind: 'settings-changed', keys: ['Mcp_Port'] })
  await vi.waitFor(async () => {
    waiting.splice(0).forEach((resolve) => resolve())
    await expect.element(port, { timeout: 50 }).toHaveValue('5')
  })
})

test('each tab stays where it was scrolled to', async () => {
  await start()
  const box = () => document.querySelector('.sections')!
  box().scrollTop = 200
  await vi.waitFor(() => expect(box().scrollTop).toBe(200))
  await new Promise((resolve) => setTimeout(resolve, 50))
  await tab('Interface').click()
  await vi.waitFor(() => expect(box().scrollTop).toBe(0))
  await tab('System').click()
  await vi.waitFor(() => expect(box().scrollTop).toBe(200))
})

test('a section that is closed in a search is open again without it', async () => {
  await start()
  const heading = page.getByRole('button', { name: texts.PREF_Category_Loggers!, exact: true })
  await search('log')
  await expect.element(heading).toHaveAttribute('aria-expanded', 'true')
  await heading.click()
  await expect.element(heading).toHaveAttribute('aria-expanded', 'false')
  await search('')
  await expect.element(heading).toHaveAttribute('aria-expanded', 'true')
})

test('a setting that has no effect now is off', async () => {
  await start(() => (program.settings.Viewport_Load_Memory_Profile = 1))
  await tab('Viewport').click()
  await expect.element(field('PREF_Viewport_Load_Memory_Budget_MB')).toBeDisabled()
  await expect.element(page.getByText('1024 MB', { exact: false })).toBeVisible()
  await list('PREF_Viewport_Load_Memory_Profile').click()
  await page.getByRole('option', { name: texts.PREF_Viewport_Load_Memory_Profile_Custom! }).click()
  await expect.element(field('PREF_Viewport_Load_Memory_Budget_MB')).toBeEnabled()
  expect(changes()).toEqual([{ Viewport_Load_Memory_Profile: CUSTOM }])
})

test('a filter preset has a name and one bit for each filter', async () => {
  await start()
  await tab('Viewport').click()
  await search(texts.PREF_FilterPreset_Header!.replace('{0}', '2'))
  await expect
    .element(field('PREF_FilerPreset_Name'))
    .toHaveValue((program.settings.Viewport_Filter_Preset_2 as Preset).Name)
  const before = program.settings.Viewport_Filter_Preset_2 as Preset
  const mapPiece = page.getByRole('checkbox', { name: texts.VIEWPORT_ENUM_RenderFilter_MapPiece!, exact: true })
  await mapPiece.click()
  // Before the program has answered
  const boxes = page.getByRole('checkbox')
  ;(boxes.elements()[0] as HTMLElement).click()
  await vi.waitFor(() => expect(changes()).toHaveLength(2))
  expect(changes()).toEqual([
    { Viewport_Filter_Preset_2: { ...before, Filters: before.Filters ^ 4 } },
    { Viewport_Filter_Preset_2: { ...before, Filters: before.Filters ^ 5 } },
  ])
  await page.getByRole('checkbox', { name: texts.VIEWPORT_ENUM_RenderFilter_All!, exact: true }).click()
  await vi.waitFor(() => expect(changes()[2]).toEqual({ Viewport_Filter_Preset_2: { ...before, Filters: 0xfffffff } }))
})

test('the language is chosen by its own name', async () => {
  await start()
  await list('PREF_Program_Language').click()
  await page.getByRole('option', { name: 'Deutsch' }).click()
  await vi.waitFor(() => expect(calls('settings/select-language')).toEqual(['Deutsch']))
})

test('a theme is chosen, and saved under another name', async () => {
  await start()
  await tab('Interface').click()
  await list('PREF_Theme_Selection').click()
  await page.getByRole('option', { name: 'Mine' }).click()
  await vi.waitFor(() => expect(calls('settings/select-theme')).toEqual(['Mine']))

  const name = field('PREF_Theme_Name')
  await name.fill('Mine')
  await page.getByRole('button', { name: texts.PREF_Theme_Builder_Save!, exact: true }).click()
  // There is one of that name
  const question = page.getByRole('dialog')
  await expect.element(question.getByText('There is a theme with this name.')).toBeVisible()
  await question.getByRole('button', { name: texts.INTERFACE_Message_Box_Cancel!, exact: true }).click()
  expect(calls('settings/export-theme')).toEqual([{ name: 'Mine', overwrite: false }])
  await page.getByRole('button', { name: texts.PREF_Theme_Builder_Save!, exact: true }).click()
  await question.getByRole('button', { name: texts.INTERFACE_Message_Box_OK!, exact: true }).click()
  await expect.element(page.getByRole('status')).toHaveTextContent('The theme Mine was saved.')
  expect(calls('settings/export-theme').at(-1)).toEqual({ name: 'Mine', overwrite: true })
  await name.fill('a/b')
  await page.getByRole('button', { name: texts.PREF_Theme_Builder_Save!, exact: true }).click()
  await expect.element(page.getByText('Not a file name.')).toBeVisible()
})

test('a colour of the theme is the user’s own once it is changed', async () => {
  await start(() => (theme.name = 'Dark'))
  await tab('Interface').click()
  await expect.element(chosen('PREF_Theme_Selection', 'Dark')).toBeVisible()
  await page
    .getByRole('button', { name: `${texts.PREF_CE_ImGui_MainBg!}: #`, exact: false })
    .first()
    .click()
  await page.getByRole('dialog').getByRole('textbox').fill('#ff0000ff')
  await tab('Interface').click()
  await vi.waitFor(() => expect(calls('settings/set-theme-color')).toHaveLength(1))
  expect(calls('settings/set-theme-color')).toEqual([{ name: 'ImGui_MainBg', color: [1, 0, 0, 1] }])
  // The rest of the program shows it at once
  expect(getComputedStyle(document.documentElement).getPropertyValue('--ImGui_MainBg')).toBe('rgb(100% 0% 0% / 1)')
  await expect.element(chosen('PREF_Theme_Selection', texts.PREF_Theme_Own_Colors!)).toBeVisible()
})

test('a folder is picked, or typed and applied when the field is left', async () => {
  await start()
  await tab('Project').click()
  const path = field('PREF_Project_Default_Mod_Directory')
  const pick = page.getByRole('button', { name: texts.DIALOG_Select!, exact: true }).first()
  picked = '/mods'
  await pick.click()
  await expect.element(path).toHaveValue('/mods')
  picked = null
  await pick.click()
  await path.fill('/elsewhere')
  await userEvent.tab()
  await vi.waitFor(() => expect(changes()).toHaveLength(2))
  expect(changes()).toEqual([
    { Project_Default_Mod_Directory: '/mods' },
    { Project_Default_Mod_Directory: '/elsewhere' },
  ])
  expect(calls('platform/pick-folder')).toHaveLength(2)
})

test('a changed setting can be put back', async () => {
  await start(() => (program.settings.Interface_Editor_Rail_Colors = { param: { X: 1, Y: 0, Z: 0 } }))
  await tab('Interface').click()
  await search(texts.PREF_Interface_Editor_Rail_Colors!)
  await expect.element(checkbox('PREF_Interface_Vanilla_Highlight')).not.toBeInTheDocument()
  const buttons = page.getByRole('button', { name: texts.PREF_Interface_Editor_Rail_Colors_Reset!, exact: true })
  const enabled = buttons.elements().filter((button) => !button.ariaDisabled) as HTMLElement[]
  expect(enabled).toHaveLength(1)
  enabled[0]!.click()
  await vi.waitFor(() => expect(changes()).toEqual([{ Interface_Editor_Rail_Colors: {} }]))
})

test('what the param definitions depend on is read again after a change', async () => {
  await start(() => program.addProject('Mine', ['param']))
  await tab('Param Editor').click()
  await checkbox('PREF_Param_Editor_Enable_Param_Meta_Override').click()
  await vi.waitFor(() => expect(calls('settings/reload-param-meta')).toHaveLength(1))
  await list('PREF_ParamReloader_Current_Offsets').click()
  await page.getByRole('option', { name: '1.16.1' }).click()
  await vi.waitFor(() => expect(changes().at(-1)).toEqual({ ParamReloader_Current_Offsets: 1 }))
})

test('what a setting is without a mouse: rounding and limits', () => {
  // Anything else would count as a mistake in the page
  expect(() => parse('many', {})).toThrow(expect.objectContaining({ code: 'Invalid' }))
  expect(fit(1.23, { min: 0.5, max: 4, perUnit: 20 })).toBe(1.25)
  expect(fit(0.1 + 0.05, {})).toBe(0.15)
  expect(fit(9, { max: 4 })).toBe(4)
  expect(parse(' 1,5 ', {})).toBe(1.5)
  expect(() => parse('', {})).toThrow()
  expect(parse('1500', { perUnit: 1 })).toBe(1500)
  // One and a half, or fifteen hundred
  expect(() => parse('1,500', { perUnit: 1 })).toThrow()
})

test('the memory profiles are those of LoadMemoryBudget.cs', () => {
  const settings = { ...newSettings(), Viewport_Load_Memory_Budget_MB: -5, Viewport_Load_Container_Readers: 3 }
  const of = (Viewport_Load_Memory_Profile: number, cores = 12) =>
    memoryLimits({ ...settings, Viewport_Load_Memory_Profile }, cores)
  expect(of(0)).toEqual({ budget: 512, readers: 2 })
  expect(of(1)).toEqual({ budget: 1024, readers: 6 })
  expect(of(1, 1)).toEqual({ budget: 1024, readers: 2 })
  expect(of(2)).toEqual({ budget: 8192, readers: 12 })
  expect(of(3)).toEqual({ budget: 0, readers: 0 })
  expect(of(CUSTOM)).toEqual({ budget: 0, readers: 3 })
})

test('Soapstone requires a separate opt-in and reports local address and listener conflicts', async () => {
  await start()
  const toggle = checkbox('PREF_Soapstone_Enable')
  await expect.element(toggle).not.toBeChecked()
  await expect.element(page.getByText(texts.PREF_Soapstone_Stopped!)).toBeVisible()
  await toggle.click()
  await expect.element(toggle).toBeChecked()
  await expect.element(page.getByText(/127\.0\.0\.1.*22720/)).toBeVisible()
  soapstone = { ...soapstone, running: false, error: 'Soapstone port in use' }
  await expect.element(page.getByText('Soapstone port in use'), { timeout: 5000 }).toBeVisible()
  await page.getByRole('button', { name: texts.PREF_Soapstone_Retry! }).click()
  await expect.element(page.getByText(/127\.0\.0\.1.*22720/)).toBeVisible()
  await toggle.click()
  await expect.element(toggle).not.toBeChecked()
  expect(calls('soapstone/enable')).toEqual([true, true, false])
  expect(changes()).toEqual([])
})
