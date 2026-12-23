import { t } from '$lib/kit'
import { editors, projectEditor, settingsEditor } from '$lib/shell/editors'
import ThemeBuilder from '../ThemeBuilder.svelte'
import ThemeChoice from '../ThemeChoice.svelte'
import {
  onlyReset,
  under,
  check,
  number,
  own,
  path,
  resetTo,
  font,
  fromColor,
  toColor,
  type Item,
  type KeyOf,
  type Section,
} from './define'

const reset = 'PREF_Interface_Editor_Rail_Colors_Reset'

/** One for each editor in the rail. */
const railColors = [projectEditor, ...editors, settingsEditor].map(({ id, title }): Item => ({
  title,
  control: {
    kind: 'color',
    get: ({ Interface_Editor_Rail_Colors: colors }) => colors[id] && toColor(colors[id]),
    set: (color, { Interface_Editor_Rail_Colors: colors }) => ({
      Interface_Editor_Rail_Colors: { ...colors, [id]: fromColor(color!) },
    }),
  },
  reset: {
    text: reset,
    change: ({ Interface_Editor_Rail_Colors: { [id]: _, ...others } }) => ({ Interface_Editor_Rail_Colors: others }),
    isDefault: ({ Interface_Editor_Rail_Colors: colors }) => !colors[id],
  },
}))

const fontPath = (key: KeyOf<string>) => path(key, font, { note: () => t('PREF_Font_Not_Used_Yet') })

export const interface_: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [
      number(
        'Interface_UI_Scale',
        { min: 0.5, max: 4, step: 0.05, perUnit: 20 },
        { reset: resetTo('Interface_UI_Scale', 1, 'PREF_Theme_Reset') },
      ),
      check('Interface_Scale_by_DPI', {
        note: () => `DPI: ${Math.round(devicePixelRatio * 100)}%\n${t('PREF_DPI_Always')}`,
      }),
      number('Interface_Font_Size', { min: 8, max: 32, perUnit: 1 }),
      check('Interface_Alias_Wordwrap_General'),
      check('Interface_Alias_Wordwrap_Map_Editor'),
      check('Interface_Alias_Wordwrap_Model_Editor'),
      check('Interface_Alias_Wordwrap_Animation_Editor'),
      check('Interface_Allow_Window_Movement'),
    ],
  },
  {
    title: 'PREF_Category_UI_Editor_Presentation',
    items: [
      check('Interface_Display_Title_Headers'),
      check('Interface_Display_Searchbar_Minimize'),
      check('Interface_Vanilla_Highlight'),
    ],
  },
  {
    title: 'PREF_Category_UI_Editor_Rail',
    items: [
      check('Interface_Editor_Rail_Text_Labels'),
      number(
        'Interface_Editor_Rail_Icon_Scale',
        { min: 0.5, max: 3, step: 0.05 },
        { reset: resetTo('Interface_Editor_Rail_Icon_Scale', 1, 'PREF_Interface_Editor_Rail_Icon_Scale_Reset') },
      ),
      onlyReset(
        'PREF_Interface_Editor_Rail_Order',
        resetTo('Interface_Editor_Rail_Order', [], 'PREF_Interface_Editor_Rail_Order_Reset'),
      ),
      ...under('PREF_Interface_Editor_Rail_Colors', railColors),
    ],
  },
  {
    title: 'PREF_Category_UI_Fonts',
    items: [
      fontPath('English_Font'),
      fontPath('Arabic_Font'),
      fontPath('Additional_Font_1'),
      fontPath('Additional_Font_2'),
      fontPath('Additional_Font_3'),
      fontPath('Additional_Font_4'),
      fontPath('Additional_Font_5'),
    ],
  },
  {
    title: 'PREF_Category_UI_Theme',
    items: [own('PREF_Theme_Selection', ThemeChoice)],
  },
  {
    title: 'PREF_Category_UI_Theme_Builder',
    items: [own('PREF_Theme_Builder', ThemeBuilder, { tip: undefined })],
  },
  {
    title: 'PREF_Category_UI_Code_Editor',
    items: [
      number('Interface_CodeEditor_TabSize', { min: 1, max: 16, perUnit: 1 }, { title: 'PREF_Code_Editor_Tab_Size' }),
      check('Interface_CodeEditor_InsertSpaces', { title: 'PREF_Code_Editor_Insert_Spaces' }),
      check('Interface_CodeEditor_ShowWhitespace', { title: 'PREF_Code_Editor_Show_Whitespace' }),
      check('Interface_CodeEditor_AutoComplete', { title: 'PREF_Code_Editor_AutoComplete' }),
      check('Interface_CodeEditor_HoverDocs', { title: 'PREF_Code_Editor_HoverDocs' }),
    ],
  },
]
