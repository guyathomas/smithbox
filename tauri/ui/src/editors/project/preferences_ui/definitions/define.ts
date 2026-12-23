/**
 * How the settings are described. A setting is data: what it is called, how it is read and changed, and what it may be. The
 * page (`Preferences.svelte`) draws them all.
 */
import type { Component } from 'svelte'
import type { ProjectId } from '$lib/api'
import type { Color } from '$lib/kit'
import type { Settings, ThemeInfo, Vector3 } from '../../../../bindings/sb-settings/settings'

export type Change = Partial<Settings>
/** The settings that hold a `T`. */
export type KeyOf<T> = { [K in keyof Settings]: Settings[K] extends T ? K : never }[keyof Settings]

/** Of the selected project. */
export type ChoiceList = 'annotationLanguages' | 'importLanguages' | 'reloaderVersions' | 'textLanguages'

export interface Choice {
  value: string
  /** The key of what it is called. */
  text: string
  /** The key of an explanation. */
  tip?: string
}

export interface Range {
  min?: number
  max?: number
  /** What one step of the grip or an arrow key adds. */
  step?: number
  /** How many values there are between two whole numbers. 1: only whole numbers. */
  perUnit?: number
}

export interface PathPicker {
  pick: 'folder' | 'file'
  /** The keys of the button and of the dialog's title. */
  button: string
  title: string
  /** Of a file, on Windows. */
  extensions?: string[]
}

interface Value<T> {
  get: (settings: Settings) => T
  set: (value: T, settings: Settings) => Change
}

export type Control =
  | ({ kind: 'check' } & Value<boolean>)
  | ({ kind: 'number'; range: Range } & Value<number>)
  | ({ kind: 'text' } & Value<string>)
  | ({ kind: 'path'; picker: PathPicker } & Value<string>)
  | ({ kind: 'choice'; choices: Choice[] | ChoiceList } & Value<string>)
  /** Undefined: none is set, and the theme's is used. */
  | ({ kind: 'color' } & Value<Color | undefined>)
  | ({ kind: 'vector' } & Value<Vector3>)
  /** One that no other setting is like. */
  | { kind: 'own'; component: Component<OwnProps>; at?: number }

export interface OwnProps {
  settings: Settings
  /** Changes some of them. */
  change: (values: Change) => Promise<void>
  theme: ThemeInfo
  /** Which one, of several that are alike. */
  at?: number
}

export interface Item {
  /** The key of its name. */
  title: string
  /** The whole name, where the text of the key isn't all of it. */
  name?: () => string
  /** The key of the explanation under it. */
  tip?: string
  /** The key of a heading that it and those after it are under. The key with `_TT` explains it. */
  under?: string
  /** Left out: there is only a button that resets it. */
  control?: Control
  /** The games that have it, by their short names. Left out: all. */
  games?: string[]
  /** Whether another setting keeps it from having an effect. */
  disabled?: (settings: Settings) => boolean
  /** More text under it. */
  note?: () => string
  /** A button that puts this back. */
  reset?: { text: string; change: (settings: Settings) => Change; isDefault: (settings: Settings) => boolean }
  /** What has to be done after a change, for the selected project. */
  after?: (project: ProjectId) => Promise<unknown>
}

export interface Section {
  /** The key of its name. */
  title: string
  items: Item[]
}

export interface Page {
  id: string
  /** The key of its name. */
  title: string
  /** Only there while the selected project has this editor loaded. */
  editor?: string
  sections: Section[]
}

/** The most common: a setting `Name` with the texts `PREF_Name` and `PREF_Name_TT`. */
type More = Omit<Item, 'title' | 'control'> & { title?: string }

function item(key: string, control: Control | undefined, more: More = {}): Item {
  const title = more.title ?? `PREF_${key}`
  return { tip: `${title}_TT`, ...more, title, control }
}

/** The same heading for all of them. */
export const under = (heading: string, items: Item[]): Item[] => items.map((item) => ({ ...item, under: heading }))

const change = <K extends keyof Settings>(key: K, value: Settings[K]): Change => ({ [key]: value }) as Change

/** `get` and `set` of a setting that is shown as it is. */
const plain = <T>(key: KeyOf<T>): Value<T> => ({
  get: (settings) => settings[key] as T,
  set: (value) => change(key, value as Settings[typeof key]),
})

export const check = (key: KeyOf<boolean>, more?: More) => item(key, { kind: 'check', ...plain<boolean>(key) }, more)

export const number = (key: KeyOf<number>, range: Range, more?: More) =>
  item(key, { kind: 'number', range, ...plain<number>(key) }, more)

/** How much of something is seen, in percent. */
export const alpha = (key: KeyOf<number>) => number(key, { min: 1, max: 100, step: 1 }, { tip: undefined })

export const text = (key: KeyOf<string>, more?: More) => item(key, { kind: 'text', ...plain<string>(key) }, more)

export const path = (key: KeyOf<string>, picker: PathPicker, more?: More) =>
  item(key, { kind: 'path', picker, ...plain<string>(key) }, more)

export const folder = (title: string): PathPicker => ({ pick: 'folder', button: 'DIALOG_Select', title })
export const font: PathPicker = { pick: 'file', button: 'PREF_Set_Font', title: 'PREF_Select_Font' }

export const vector = (key: KeyOf<Vector3>, more?: More) => item(key, { kind: 'vector', ...plain<Vector3>(key) }, more)

/** One of a few, stored as its place in the list. */
export const choice = (key: KeyOf<number>, choices: (string | Omit<Choice, 'value'>)[] | ChoiceList, more?: More) =>
  item(
    key,
    {
      kind: 'choice',
      choices: Array.isArray(choices)
        ? choices.map((one, at) => ({ value: String(at), ...(typeof one === 'string' ? { text: one } : one) }))
        : choices,
      get: (settings) => String(settings[key]),
      set: (value) => change(key, Number(value)),
    },
    more,
  )

/** One of a list that the selected project gives, stored as its name. */
export const named = (key: KeyOf<string>, choices: ChoiceList, more?: More) =>
  item(key, { kind: 'choice', choices, ...plain<string>(key) }, more)

export const toColor = ({ X, Y, Z }: Vector3, most = 1): Color => ({ r: X / most, g: Y / most, b: Z / most, a: 1 })
export const fromColor = ({ r, g, b }: Color, most = 1): Vector3 => ({ X: r * most, Y: g * most, Z: b * most })

/** `most` is what a part of the colour is at most in the file. */
export const color = (key: KeyOf<Vector3>, more?: More & { most?: 1 | 255 }) => {
  const { most, ...rest } = more ?? {}
  return item(
    key,
    {
      kind: 'color',
      get: (settings) => toColor(settings[key], most),
      set: (value) => change(key, fromColor(value!, most)),
    },
    { tip: undefined, ...rest },
  )
}

export const own = (title: string, component: Component<OwnProps>, more?: More & { at?: number }): Item => {
  const { at, ...rest } = more ?? {}
  return item(title, { kind: 'own', component, at }, { title, ...rest })
}

export const onlyReset = (title: string, reset: Item['reset']) => item(title, undefined, { title, reset })

/** Puts the setting back to what it is in a new installation. */
export const resetTo = <K extends keyof Settings>(key: K, value: Settings[K], text: string): Item['reset'] => ({
  text,
  change: () => change(key, value),
  isDefault: (settings) => JSON.stringify(settings[key]) === JSON.stringify(value),
})
