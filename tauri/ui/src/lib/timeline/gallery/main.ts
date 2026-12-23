/** The timeline as three editors use it, with made-up data and without Rust. */
import { mount } from 'svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { startKit } from '$lib/kit'
import { texts as kitTexts } from '$lib/kit/gallery/assets'
import Gallery from './Gallery.svelte'
import { texts } from './texts'

const handlers: Record<string, unknown> = {
  'settings/theme': () => ({ name: '', colors: {} }),
  'settings/localization': () => ({ language: 'English', texts: { ...kitTexts, ...texts } }),
  'settings/get': () => ({}),
}
mockBackend(handlers as MockHandlers)

void startKit().then(() => mount(Gallery, { target: document.getElementById('app')! }))
