/** Against the lists of the C# program (`PreferencesUtil`): the same tabs, sections and settings in the same order. */
import { beforeAll, describe, expect, test } from 'vitest'
import { setTexts, t } from '$lib/kit'
import { themes } from '$lib/kit/gallery/assets'
import type { Settings } from '../../../bindings/sb-settings/settings'
import wanted from '../../../../../crates/ed-project/tests/fixtures/preferences_ui/preferences.json'
import { pages } from './definitions'
import type { Item } from './definitions/define'
import { themeColors } from './definitions/theme'
import { filters } from './filters'
import { newSettings, texts } from './testing'

interface Theirs {
  title: string
  tip: string | null
  games: string[]
}

const tabs: Record<string, keyof typeof wanted.tabs> = {
  system: 'System',
  project: 'Project',
  interface: 'Interface',
  viewport: 'Viewport',
  map: 'MapEditor',
  param: 'ParamEditor',
  text: 'TextEditor',
  gparam: 'GparamEditor',
  texture: 'TextureViewer',
  tae: 'TimeActEditor',
}
/** What the C# program has in one item with a loop, or in an item without a name. */
const isOne = ({ title, under }: Item) =>
  title === 'PREF_FilterPreset_Header' || (under !== undefined && under !== 'PREF_Interface_Editor_Rail_Colors')
/** The last is left to the MCP server. */
const isGroup = ({ title }: Theirs) =>
  ['SYS_Blank', 'PREF_Interface_Editor_Rail_Colors', 'PREF_Mcp_Tool_Groups', 'PREF_Mcp_Status'].includes(title)

beforeAll(() => setTexts(texts))

test('no tab with settings is left out', () => {
  const full = Object.entries(wanted.tabs).filter(([, sections]) => sections.length > 0)
  expect(pages.map(({ id }) => tabs[id]).sort()).toEqual(full.map(([name]) => name).sort())
})

describe.each(pages)('$id', ({ id, sections }) => {
  const theirs = wanted.tabs[tabs[id]!] as { title: string; items: Theirs[] }[]

  test('has the same sections', () => {
    expect(sections.map(({ title }) => title)).toEqual(theirs.map(({ title }) => title))
  })

  test.each(sections)('$title has the same settings', ({ title, items }) => {
    const mine = items.filter((item) => !isOne(item)).map(({ title, games }) => ({ title, games: games ?? [] }))
    const all = theirs.find((section) => section.title === title)!.items
    expect(mine).toEqual(
      all
        .filter((item) => !isGroup(item))
        // A mistake there: the key has no text
        .map(({ title, games }) => ({ title: title.replace(/Strip_AC6e$/, 'Strip_AC6'), games })),
    )
  })

  test('has a text for all it shows', () => {
    const items = sections.flatMap((section) => section.items)
    const keys = [
      ...sections.map(({ title }) => title),
      ...items.map(({ title }) => title),
      ...items.flatMap(({ under, reset }) => [under, reset?.text]),
      ...items.flatMap(({ control }) => {
        if (control?.kind === 'path') return [control.picker.button, control.picker.title]
        if (control?.kind === 'choice' && Array.isArray(control.choices)) return control.choices.map(({ text }) => text)
        return []
      }),
    ].filter((key) => key !== undefined)
    // An enum of the C# program has some names in itself
    const names = new Set(Object.values(wanted.choices).flat())
    expect(keys.filter((key) => !texts[key] && !names.has(key))).toEqual([])
    const tips = items.flatMap(({ tip, under }) => [tip, under && `${under}_TT`]).filter((tip) => tip !== undefined)
    expect(tips.filter((tip) => texts[tip] === undefined)).toEqual([])
  })

  test('each setting is read and written as it is', () => {
    const settings = newSettings()
    for (const { control } of sections.flatMap((section) => section.items)) {
      if (!control || control.kind === 'own') continue
      const value = control.get(settings)
      if (value === undefined) continue
      // The same value again changes nothing
      const change = control.set(value as never, settings)
      for (const [key, next] of Object.entries(change)) expect(next).toEqual(settings[key as keyof Settings])
      expect(Object.keys(change)).toHaveLength(1)
    }
  })
})

test('the choices are those of the enums', () => {
  const byName = wanted.choices as Record<string, string[]>
  const settings = newSettings()
  const checked: string[] = pages
    .flatMap(({ sections }) => sections.flatMap(({ items }) => items))
    .flatMap(({ control }) => {
      if (control?.kind !== 'choice' || !Array.isArray(control.choices)) return []
      const name = Object.keys(control.set('0', settings))[0]!
      if (!byName[name]) return []
      expect(
        control.choices.map(({ text }) => text),
        name,
      ).toEqual(byName[name])
      return [name]
    })
  expect(checked.sort()).toEqual([
    'GparamEditor_Color_Edit_Mode',
    'ParamEditor_CompressionOverride',
    'ParamEditor_FieldNameMode',
    'ParamEditor_Field_List_Field_Layout_Display_Type',
    'ParamEditor_Field_List_Tooltip_Mode',
    'ParamEditor_Field_List_Unsorted_Field_Placement',
  ])
})

test('the render filters are in the order of their bits', () => {
  expect(filters.map((filter) => `VIEWPORT_ENUM_RenderFilter_${filter}`)).toEqual(
    wanted.filters.filter((key) => !key.endsWith('_All')),
  )
})

test('the colours of the themes can be changed, and have names', () => {
  const colors = Object.values(themeColors).flat()
  expect(colors.filter((color) => !texts[`PREF_CE_${color}`])).toEqual([])
  const headings = Object.keys(themeColors)
  expect(headings.filter((key) => !texts[key] || texts[`${key}_TT`] === undefined)).toEqual([])
  expect(new Set(colors).size).toBe(colors.length)
  // These are in the files, but the C# program doesn't let the user change them either
  expect(Object.keys(themes['Dark']!).filter((color) => !colors.includes(color))).toEqual([
    'ImGui_MultipleInput_Background',
    'ImGui_ErrorInput_Background',
    'ImGui_TextEditor_ModifiedTextEntry_Text',
    'ImGui_TextEditor_UniqueTextEntry_Text',
    'ImGui_TimeAct_InfoText_1_Color',
    'ImGui_TimeAct_InfoText_2_Color',
    'ImGui_TimeAct_InfoText_3_Color',
    'ImGui_TimeAct_InfoText_4_Color',
  ])
})

test('the MCP server has the same tool groups', () => {
  const groups = pages[0]!.sections.at(-1)!.items.filter(({ under }) => under)
  const settings = newSettings()
  expect(
    groups.map(({ title, control }) => ({
      Key: Object.keys(
        (control as { set: (mode: string, of: Settings) => Settings }).set('On', settings).Mcp_Tool_Groups,
      )[0],
      LocKey: title,
    })),
  ).toEqual(wanted.toolGroups)
  expect(t('PREF_Mcp_Group_Params')).toBe('Params')
})
