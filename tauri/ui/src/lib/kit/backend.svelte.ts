/**
 * What the kit takes from core-settings: the theme, the texts and the few settings that change how it looks. Everything the
 * kit knows about those commands is in this file.
 */
import { ApiError, callApp, onEvent, onMissedEvents } from '$lib/api'
import { fontPreferences, fontSlots } from './fonts'
import { format } from './format'

/** As `settings/theme` gives it: red, green, blue and opacity from 0 to 1, by the C# name. */
export type Colors = Record<string, [number, number, number, number]>

/** The settings of the C# program that the kit follows, with its defaults. */
export interface Look {
  Interface_Vanilla_Highlight: boolean
  Interface_Alias_Wordwrap_General: boolean
  Interface_Alias_Wordwrap_Map_Editor: boolean
  Interface_Alias_Wordwrap_Model_Editor: boolean
  Interface_UI_Scale: number
  Interface_Font_Size: number
  Interface_Scale_by_DPI: boolean
  Interface_Display_Searchbar_Minimize: boolean
  Interface_Searchbar_Fixed_Width: boolean
  Interface_Display_Title_Headers: boolean
  Interface_Allow_Window_Movement: boolean
}

let texts = $state.raw<Record<string, string>>({})

const state = $state<Look>({
  Interface_Vanilla_Highlight: true,
  Interface_Alias_Wordwrap_General: true,
  Interface_Alias_Wordwrap_Map_Editor: true,
  Interface_Alias_Wordwrap_Model_Editor: true,
  Interface_UI_Scale: 1,
  Interface_Font_Size: 14,
  Interface_Scale_by_DPI: true,
  Interface_Display_Searchbar_Minimize: true,
  Interface_Searchbar_Fixed_Width: true,
  Interface_Display_Title_Headers: false,
  Interface_Allow_Window_Movement: true,
})
export const look: Readonly<Look> = state

/** GUI.DisplaySectionAlias truncates first. Only a wrapped alias needs a variable-height list. */
export function aliasMode(truncate?: boolean, wrap = look.Interface_Alias_Wordwrap_General) {
  return truncate ? 'cut' : wrap ? 'wrap' : 'full'
}

/** The text for a key in the user's language, with the .NET arguments filled in. An unknown key is its own text. */
export function t(key: string, ...args: unknown[]): string {
  const text = Object.hasOwn(texts, key) ? texts[key]! : key
  return args.length ? format(text, args) : text
}

/** For keys made from data, which may not be there. */
export const hasText = (key: string): boolean => Object.hasOwn(texts, key)

export function setTexts(table: Record<string, string>) {
  texts = table
}

export function setLook(values: Partial<Look>) {
  Object.assign(state, values)
  applyScale()
}

function applyScale() {
  // The webview already scales CSS pixels. Cancel that factor only when the user disables it.
  const ratio = window.devicePixelRatio
  const scale =
    state.Interface_UI_Scale / (!state.Interface_Scale_by_DPI && Number.isFinite(ratio) && ratio > 0 ? ratio : 1)
  const size = state.Interface_Font_Size * scale
  // A broken file must not make the program unreadable
  document.documentElement.style.fontSize = `${Math.min(Math.max(size || 14, 6), 60)}px`
  document.documentElement.style.setProperty('--kit-search-width', `${80 * scale}px`)
}

/** A move between monitors can change the ratio even if the window stays the same size. */
function trackScale() {
  let current: MediaQueryList
  function watch() {
    applyScale()
    current = matchMedia(`(resolution: ${devicePixelRatio}dppx)`)
    current.addEventListener('change', watch, { once: true })
  }
  watch()
  return () => current.removeEventListener('change', watch)
}

const applied = new Set<string>()

/** Sets `--<name>` for each colour. A colour that is missing keeps the C# default. */
export function setTheme(colors: Colors) {
  const root = document.documentElement
  for (const name of applied) root.style.removeProperty(name)
  applied.clear()
  for (const [name, color] of Object.entries(colors)) {
    root.style.setProperty(`--${name}`, css(color))
    applied.add(`--${name}`)
  }
  // For what the webview draws by itself
  const [r, g, b] = colors.ImGui_MainBg ?? [0, 0, 0]
  root.style.colorScheme = 0.3 * r + 0.6 * g + 0.1 * b > 0.5 ? 'light' : 'dark'
}

const css = ([r, g, b, a]: Colors[string]) => `rgb(${r * 100}% ${g * 100}% ${b * 100}% / ${a})`

async function loadTheme() {
  setTheme((await callApp('settings/theme')).colors)
}

async function loadTexts() {
  setTexts((await callApp('settings/localization')).texts)
}

/**
 * Loads the theme and the texts, and again when they change. Call it once before the first component is shown. What can't
 * be loaded keeps its default, and `failed` gets the reasons.
 */
export async function startKit(): Promise<{ failed: ApiError[]; stop: () => void }> {
  const failed: ApiError[] = []
  const fonts = fontPreferences()
  const keys = Object.keys(state) as (keyof Look)[]
  let latest = 0
  async function loadLook() {
    const request = ++latest
    const values = await callApp('settings/get', { keys: [...keys, ...fontSlots] })
    if (latest !== request) return
    setLook(Object.fromEntries(keys.filter((key) => values[key] !== undefined).map((key) => [key, values[key]])))
    fonts.apply(values)
  }
  const load = async (what: () => Promise<void>) => {
    try {
      await what()
    } catch (error) {
      failed.push(ApiError.from(error))
    }
  }
  const all = () => Promise.all([load(loadTheme), load(loadTexts), load(loadLook)])
  const stops = [
    () => {
      latest++
      fonts.stop()
    },
    trackScale(),
    onEvent('settings-changed', () => void Promise.all([load(loadTheme), load(loadLook)])),
    onEvent('locale-changed', () => void load(loadTexts)),
    onMissedEvents(() => void all()),
  ]
  await all()
  return { failed: [...failed], stop: () => stops.forEach((stop) => stop()) }
}
