/**
 * The window with made-up editors and without Rust, to look at: `shell.html?theme=Parchment`. The layout is kept for the
 * session.
 */
import { mount } from 'svelte'
import { startKit } from '$lib/kit'
import { fakeLists, type FakeRow } from '$lib/kit/testing'
import App from '../../../App.svelte'
import { startShell } from '..'
import { fakeProgram } from '../testing'
import { texts, themes } from './assets'
import { defineDemo } from './panels'

const words = ['Wanderer', 'Knight', 'Sorcerer', 'Hound', 'Troll', 'Merchant', 'Giant Crab', 'Soldier']
const status = ['Unchanged', 'Unchanged', 'Modified', 'Unchanged', 'Added'] as const
const npcs: FakeRow[] = Array.from({ length: 20_000 }, (_, at) => ({
  id: at + 1,
  cells: [`${10_000 + at * 10}  ${words[at % words.length]}`],
  vanilla: status[at % 7] ?? 'Unchanged',
}))

const query = new URLSearchParams(location.search)
defineDemo()
const program = fakeProgram({
  'settings/theme': () => ({ name: '', colors: themes[query.get('theme') ?? ''] ?? {} }),
  'settings/localization': () => ({ language: 'English', texts }),
  'edit/steps': () => ({
    version: 1,
    refused: null,
    undo: [{ id: 1, name: 'Edit hp', details: null }],
    redo: [],
  }),
  'page/layout': () => sessionStorage.getItem('layout'),
  'page/save-layout': (text) => {
    sessionStorage.setItem('layout', text)
    return null
  },
})
program.mock.use(fakeLists({ npcs }, program.mock.emit).handlers)
Object.assign(globalThis, { program })
if (query.has('labels')) program.settings.Interface_Editor_Rail_Text_Labels = true

if (!query.has('empty')) {
  program.addProject('Convergence', ['param', 'text'])
  const project = program.addProject('Shadow Rebalance', ['param', 'text', 'map'])
  program.unsaved[project.id] = [
    { editor: 'param', name: 'regulation.bin: NpcParam', doc: 1 },
    { editor: 'param', name: 'regulation.bin: Bullet', doc: 2 },
  ]
}

await startKit()
await startShell()
mount(App, { target: document.getElementById('app')! })
program.log({ text: 'Loaded the project "Shadow Rebalance".' })
program.log({ level: 'Warning', text: 'The file dictionary has no name for 3 files in Data2.', details: 'Data2.bhd' })
