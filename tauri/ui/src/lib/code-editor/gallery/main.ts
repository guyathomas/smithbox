/** The script editor and the text box on one page, with made-up texts and without Rust. */
import { mount } from 'svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { startKit } from '$lib/kit'
import { texts } from '$lib/kit/gallery/assets'
import widgetTexts from '../../../../../../src/Smithbox.Data/Assets/Localization/English/Code-Editor.json'
import ownTexts from '../../../../../assets/Localization/English/core-code-editor.json'
import Gallery from './Gallery.svelte'

const settings = {
  Interface_CodeEditor_TabSize: 4,
  Interface_CodeEditor_InsertSpaces: false,
  Interface_CodeEditor_ShowWhitespace: false,
}
const entries = [...widgetTexts.Entries, ...ownTexts.Entries]
const all = { ...texts, ...Object.fromEntries(entries.map(({ Key, Text }) => [Key, Text])) }

const handlers: Record<string, unknown> = {
  'settings/theme': () => ({ name: '', colors: {} }),
  'settings/localization': () => ({ language: 'English', texts: all }),
  'settings/get': () => settings,
  'platform/read-clipboard': () => 'pasted()',
}
const mock = mockBackend(handlers as MockHandlers)

function set(changed: Partial<typeof settings>) {
  Object.assign(settings, changed)
  mock.emit({ kind: 'settings-changed', keys: Object.keys(changed) })
}

void startKit().then(() => mount(Gallery, { target: document.getElementById('app')!, props: { set } }))
