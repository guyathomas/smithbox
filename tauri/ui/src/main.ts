import { mount } from 'svelte'
import { startKit } from '$lib/kit'
import { startShell } from '$lib/shell'
import App from './App.svelte'

// Every editor says here what it has; its components are loaded when they are shown
import.meta.glob('/src/editors/*/*/panels.ts', { eager: true })

const { failed } = await startKit()
// Without the theme, the texts and the settings there is no program behind the page
const failure = failed.length === 3 ? failed[0] : undefined
if (!failure) await startShell()

mount(App, { target: document.getElementById('app')!, props: { failure } })
