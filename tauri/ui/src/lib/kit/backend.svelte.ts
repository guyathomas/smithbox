/**
 * What the kit takes from core-settings: the theme, the texts and the few settings that change how it looks. Everything the
 * kit knows about those commands is in this file.
 */
import { ApiError, onEvent, onMissedEvents } from '$lib/api'
import { send } from '$lib/api/send'
import { format } from './format'

/** As `settings/theme` gives it: red, green, blue and opacity from 0 to 1, by the C# name. */
export type Colors = Record<string, [number, number, number, number]>

/** The settings of the C# program that the kit follows, with its defaults. */
export interface Look {
  Interface_Vanilla_Highlight: boolean
  Interface_Alias_Wordwrap_General: boolean
  Interface_UI_Scale: number
  Interface_Font_Size: number
}

let texts = $state.raw<Record<string, string>>({})

const state = $state<Look>({
  Interface_Vanilla_Highlight: true,
  Interface_Alias_Wordwrap_General: true,
  Interface_UI_Scale: 1,
  Interface_Font_Size: 14,
})
export const look: Readonly<Look> = state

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
  const size = state.Interface_Font_Size * state.Interface_UI_Scale
  // A broken file must not make the program unreadable
  document.documentElement.style.fontSize = `${Math.min(Math.max(size || 14, 6), 60)}px`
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

const ask = <R>(name: string, args: unknown = null) => send({ name, project: null, args }) as Promise<R>

async function loadTheme() {
  setTheme((await ask<{ colors: Colors }>('settings/theme')).colors)
}

async function loadTexts() {
  setTexts((await ask<{ texts: Record<string, string> }>('settings/localization')).texts)
}

async function loadLook() {
  setLook(await ask<Partial<Look>>('settings/get', { keys: Object.keys(state) }))
}

/**
 * Loads the theme and the texts, and again when they change. Call it once before the first component is shown. What can't
 * be loaded keeps its default, and `failed` gets the reasons.
 */
export async function startKit(): Promise<{ failed: ApiError[]; stop: () => void }> {
  const failed: ApiError[] = []
  const load = async (what: () => Promise<void>) => {
    try {
      await what()
    } catch (error) {
      failed.push(ApiError.from(error))
    }
  }
  const all = () => Promise.all([load(loadTheme), load(loadTexts), load(loadLook)])
  const stops = [
    onEvent('settings-changed', () => void Promise.all([load(loadTheme), load(loadLook)])),
    onEvent('locale-changed', () => void load(loadTexts)),
    onMissedEvents(() => void all()),
  ]
  await all()
  return { failed: [...failed], stop: () => stops.forEach((stop) => stop()) }
}
