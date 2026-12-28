import { expect, test, vi } from 'vitest'
import roboto from '$fonts/RobotoMono-Light.ttf?url'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { look, setLook, startKit } from '..'
import { fontPreferences } from '../fonts'

const stack = () => document.documentElement.style.getPropertyValue('--kit-font')

test('the English slot leaves Korean, Chinese, Cyrillic and Vietnamese to the additional fonts', async () => {
  expect(await document.fonts.load("16px 'Smithbox English'", 'abc')).toHaveLength(1)
  for (const text of ['한글', 'ᄀ', '漢字', 'Б', 'ậ']) {
    expect(await document.fonts.load("16px 'Smithbox English'", text)).toHaveLength(0)
    const faces = await document.fonts.load("16px 'Smithbox CJK'", text)
    expect(faces.some((face) => face.status === 'loaded')).toBe(true)
  }
}, 30_000)

test('bundled fonts need no file requests and follow the configured order', () => {
  const mock = mockBackend()
  const fonts = fontPreferences()
  try {
    fonts.apply({
      English_Font: 'Assets\\Fonts\\RobotoMono-Light.ttf',
      Arabic_Font: 'Assets/Fonts/Vazirmatn-Regular.ttf',
      Additional_Font_1: 'Assets/Fonts/NotoSansCJKtc-Light.otf',
    })
    expect(stack()).toMatch(/Smithbox English.*Smithbox Arabic.*Smithbox CJK/)
    fonts.apply({ Arabic_Font: '' })
    expect(stack()).not.toContain('Smithbox Arabic')
    expect(mock.calls).toHaveLength(0)
  } finally {
    fonts.stop()
  }
  expect(stack()).toBe('')
})

test('a selected font loads once from bytes and is released when cleared', async () => {
  const file = await (await fetch(roboto)).arrayBuffer()
  const read = vi.fn((_slot: string) => file)
  mockBackend({ 'settings/font': read })
  const fonts = fontPreferences()
  try {
    fonts.apply({ English_Font: '/my/font.ttf' })
    await vi.waitFor(() => expect(stack()).toContain('Smithbox English_Font'), { timeout: 5000 })
    expect(read.mock.calls[0]?.[0]).toBe('English_Font')
    const selected = () => [...document.fonts].find((face) => face.family === 'Smithbox English_Font')
    expect(selected()?.status).toBe('loaded')
    fonts.apply({ English_Font: '/my/font.ttf' })
    expect(read).toHaveBeenCalledTimes(1)
    fonts.apply({ English_Font: '' })
    expect(selected()).toBeUndefined()
    expect(stack()).toBe('')
  } finally {
    fonts.stop()
  }
})

test('a delayed settings answer cannot undo a newer choice of fonts and panel options', async () => {
  let answer!: (value: { English_Font: string; Interface_Display_Title_Headers: boolean }) => void
  const before = look.Interface_Display_Title_Headers
  const mock = mockBackend({
    'settings/theme': () => ({ name: 'x', colors: {} }),
    'settings/localization': () => ({ language: 'English', texts: {} }),
    'settings/get': () => ({}),
  } as MockHandlers)
  const kit = await startKit()
  try {
    mock.use({ 'settings/get': () => new Promise((resolve) => (answer = resolve)) })
    mock.emit({ kind: 'settings-changed', keys: [] })
    await vi.waitFor(() => expect(answer).toBeDefined())
    mock.use({
      'settings/get': () => ({
        English_Font: 'Assets/Fonts/RobotoMono-Light.ttf',
        Interface_Display_Title_Headers: true,
      }),
    })
    mock.emit({ kind: 'settings-changed', keys: [] })
    await vi.waitFor(() => expect(stack()).toContain('Smithbox English'))
    answer({ English_Font: '', Interface_Display_Title_Headers: false })
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(look.Interface_Display_Title_Headers).toBe(true)
    expect(stack()).toContain('Smithbox English')
  } finally {
    kit.stop()
    setLook({ Interface_Display_Title_Headers: before })
  }
})
