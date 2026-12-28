import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { Checkbox, ColorField, Combo, icons, look, SearchField, setLook, setTexts, setTheme, startKit, t } from '..'
import { fromHex, fromHsv, toHex, toHsv } from '../color'
import { format } from '../format'
import { themes } from '../gallery/assets'
import { latest } from '../latest'

const later = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
const refused = (message: string) => new ApiError({ code: 'Invalid', message, details: null })

test('texts are filled in as .NET does', () => {
  expect(format('{0} of {1}', [1, 'two'])).toBe('1 of two')
  expect(format('{0:D6} {0:X2} {1:F2} {1:0.##} {1:0.00} {2:0}', [42, 1.5, 2.6])).toBe('000042 2A 1.50 1.5 1.50 3')
  expect(format('{0:X} {0:D4} {1:0.###} {2,5}|{2,-5}|', [-1, 1.23456, 'ab'])).toBe('FFFFFFFF -0001 1.235    ab|ab   |')
  expect(format('{{0}} {1}', ['a'])).toBe('{0} {1}')
  expect(format('{0}', [null])).toBe('')
  setTexts({ A: 'Row {0}', constructor: 'c' })
  expect(t('A', 5)).toBe('Row 5')
  expect(t('A')).toBe('Row {0}')
  expect([t('Missing', 1), t('toString')]).toEqual(['Missing', 'toString'])
})

test('the kit follows the settings of the program', async () => {
  let red = 1
  let text = 'Hello'
  let highlight = false
  const mock = mockBackend({
    'settings/theme': () => ({ name: 'x', colors: { ImGui_MainBg: [red, 0, 0, 0.5] } }),
    'settings/localization': () => ({ language: 'English', texts: { A: text } }),
    'settings/get': () => ({ Interface_Vanilla_Highlight: highlight, Interface_UI_Scale: 2 }),
  } as MockHandlers)
  const { failed, stop } = await startKit()
  const variable = () => document.documentElement.style.getPropertyValue('--ImGui_MainBg')
  expect(failed).toEqual([])
  expect([variable(), t('A'), look.Interface_Vanilla_Highlight]).toEqual(['rgb(100% 0% 0% / 0.5)', 'Hello', false])
  expect(document.documentElement.style.fontSize).toBe('28px')

  red = 0
  highlight = true
  mock.emit({ kind: 'settings-changed', keys: [] })
  await vi.waitFor(() => expect([variable(), look.Interface_Vanilla_Highlight]).toEqual(['rgb(0% 0% 0% / 0.5)', true]))
  text = '你好'
  mock.emit({ kind: 'locale-changed' })
  await vi.waitFor(() => expect(t('A')).toBe('你好'))
  stop()

  mockBackend({})
  const without = await startKit()
  expect(without.failed).toHaveLength(3)
  without.stop()
  setTheme({})
  expect(variable()).toBe('')
  document.documentElement.style.fontSize = ''
})

test('only compensate for the webview pixel ratio when DPI scaling is off', () => {
  const root = document.documentElement
  const before = { ...look }
  try {
    vi.stubGlobal('devicePixelRatio', 2)
    setLook({ Interface_UI_Scale: 1.5, Interface_Font_Size: 16, Interface_Scale_by_DPI: true })
    expect(root.style.fontSize).toBe('24px')
    expect(root.style.getPropertyValue('--kit-search-width')).toBe('120px')
    setLook({ Interface_Scale_by_DPI: false })
    expect(root.style.fontSize).toBe('12px')
    expect(root.style.getPropertyValue('--kit-search-width')).toBe('60px')
  } finally {
    vi.unstubAllGlobals()
    setLook(before)
  }
})

test('the colours before the theme arrives are those of the C# program', () => {
  const probe = document.body.appendChild(document.createElement('i'))
  const read = (color: string) => {
    probe.style.color = ''
    probe.style.color = color
    return getComputedStyle(probe).color
  }
  // Dark.json is UI.cs as it once was, so not every colour is in it
  const { ImGui_MainBg, ImGui_Border, ImGui_Selection, ImGui_Default_Text_Color } = themes.Dark!
  for (const [name, color] of Object.entries({
    ImGui_MainBg,
    ImGui_Border,
    ImGui_Selection,
    ImGui_Default_Text_Color,
  })) {
    const [r, g, b, a] = color!
    expect(read(`var(--${name})`)).toBe(read(`rgb(${r! * 100}% ${g! * 100}% ${b! * 100}% / ${a})`))
  }
  probe.remove()
})

test('icons are in the font', async () => {
  await document.fonts.load('16px "Fork Awesome"')
  expect(document.fonts.check('16px "Fork Awesome"')).toBe(true)
  expect(icons.Search).toBe(0xf002)
  expect(Object.keys(icons).length).toBeGreaterThan(700)
})

test('latest keeps only the newest call', async () => {
  const seen: number[] = []
  const run = latest(async (value: number) => {
    seen.push(value)
    await later(10)
  })
  for (let value = 0; value < 5; value++) run.call(value)
  await vi.waitFor(() => expect(seen).toEqual([0, 4]))
})

test('colours', () => {
  const orange = { r: 1, g: 0.5, b: 0, a: 1 }
  const back = fromHsv(toHsv(orange), 1)
  expect([back.r, back.g, back.b].map((part) => part.toFixed(4))).toEqual(['1.0000', '0.5000', '0.0000'])
  expect(toHex(fromHex('#12ab7F', 1)!, false)).toBe('#12AB7F')
  expect(fromHex('f00', 0.5)).toEqual({ r: 1, g: 0, b: 0, a: 0.5 })
  expect(fromHex('#12345', 1)).toBeUndefined()
})

test('SearchField waits, drops old answers and clears by Escape', async () => {
  const answers: ((error?: unknown) => void)[] = []
  const onfilter = vi.fn(
    (_text: string, _exact: boolean) =>
      new Promise<void>((resolve, reject) => answers.push((error) => (error ? reject(error) : resolve()))),
  )
  const onleave = vi.fn()
  const page = await render(SearchField, { value: '', exact: false, onfilter, onleave, label: 'Find' })
  const field = page.getByLabelText('Find')
  await field.click()
  await userEvent.keyboard('abc')
  expect(onfilter).not.toHaveBeenCalled()
  await vi.waitFor(() => expect(onfilter).toHaveBeenCalledExactlyOnceWith('abc', false))
  await userEvent.keyboard('d')
  await vi.waitFor(() => expect(onfilter).toHaveBeenLastCalledWith('abcd', false))
  answers[0]!(refused('old'))
  answers[1]!(refused('new'))
  await expect.element(page.getByRole('alert')).toHaveTextContent('new')
  await expect.element(field).toHaveAttribute('aria-invalid', 'true')

  await userEvent.keyboard('{Escape}')
  expect(onfilter).toHaveBeenLastCalledWith('', false)
  await expect.element(field).toHaveValue('')
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('x{ArrowDown}')
  expect(onfilter).toHaveBeenLastCalledWith('x', false)
  expect(onleave).toHaveBeenCalled()
  await page.getByRole('checkbox').click()
  expect(onfilter).toHaveBeenLastCalledWith('x', true)
})

test('the width button updates the shared setting and hiding it always stretches the filter', async () => {
  const before = { ...look }
  const set = vi.fn()
  mockBackend({
    'settings/set': ({ values }) => {
      set(values)
      setLook(values)
      return null
    },
  })
  try {
    setLook({
      Interface_UI_Scale: 1,
      Interface_Display_Searchbar_Minimize: true,
      Interface_Searchbar_Fixed_Width: true,
    })
    const page = await render(SearchField, { value: 'text', onfilter: () => {}, label: 'Filter' })
    const input = page.getByLabelText('Filter', { exact: true })
    const width = () => input.element().getBoundingClientRect().width
    const toggle = page.getByRole('button', { name: 'EDITOR_Search_Size_Toggle_TT' })
    expect(width()).toBeCloseTo(80, 0)
    await toggle.click()
    expect(set).toHaveBeenCalledWith({ Interface_Searchbar_Fixed_Width: false })
    await vi.waitFor(() => expect(width()).toBeGreaterThan(80))
    await toggle.click()
    await vi.waitFor(() => expect(width()).toBeCloseTo(80, 0))
    setLook({ Interface_Display_Searchbar_Minimize: false })
    await expect.element(toggle).not.toBeInTheDocument()
    expect(width()).toBeGreaterThan(80)
    await expect.element(input).toHaveValue('text')
  } finally {
    setLook(before)
  }
})

test('a filter that is set elsewhere shows', async () => {
  const page = await render(SearchField, { value: '', onfilter: () => {}, label: 'Find' })
  await page.getByLabelText('Find').fill('mine')
  await later(600)
  await page.rerender({ value: 'theirs' })
  await expect.element(page.getByLabelText('Find')).toHaveValue('theirs')
})

test('Checkbox gives its target and goes back when refused', async () => {
  // A box has no place for the reason, so the window gets it, and with it the log
  const lost = vi.fn((event: PromiseRejectionEvent) => event.preventDefault())
  window.addEventListener('unhandledrejection', lost)
  const onchange = vi.fn(async () => {
    await later(20)
    throw refused('no')
  })
  const page = await render(Checkbox, {
    props: {
      checked: false,
      target: 7,
      label: 'Box',
      onchange,
    },
  })
  const box = page.getByLabelText('Box')
  await box.click()
  expect(onchange).toHaveBeenCalled()
  await expect.element(box).not.toBeChecked()
  await vi.waitFor(() => expect(lost).toHaveBeenCalled())
  window.removeEventListener('unhandledrejection', lost)
})

const options = Array.from({ length: 3000 }, (_, at) => ({ value: String(at), label: `Choice ${at}` }))

test('Combo filters, and gives the target from when it was opened', async () => {
  const onselect = vi.fn()
  const page = await render(Combo<number>, { props: { value: '5', options, target: 1, onselect, label: 'Kind' } })
  const button = page.getByRole('combobox', { name: 'Kind: Choice 5' })
  await button.click()
  await expect.element(page.getByRole('option', { name: 'Choice 5', exact: true })).toBeVisible()
  expect(document.querySelectorAll('[role=option]').length).toBeLessThan(40)
  await page.rerender({ target: 2 })
  await userEvent.keyboard('CHOICE 2999')
  await expect.element(page.getByRole('option')).toHaveTextContent('Choice 2999')
  await userEvent.keyboard('{Enter}')
  expect(onselect).toHaveBeenCalledExactlyOnceWith('2999', 1)
  await expect.element(button).toHaveFocus()

  await button.click()
  await userEvent.keyboard('{ArrowDown}{Escape}')
  await expect.element(page.getByRole('option')).not.toBeInTheDocument()
  expect(onselect).toHaveBeenCalledTimes(1)
})

test('Combo can ask for its options, and shows why it could not', async () => {
  let fail = true
  const ask = async () => {
    if (fail) throw refused('no list')
    return options
  }
  const page = await render(Combo, { value: 'odd', text: 'odd (unknown)', options: ask, label: 'Kind' })
  const button = page.getByRole('combobox', { name: 'Kind: odd (unknown)' })
  await button.click()
  await expect.element(page.getByRole('alert')).toHaveTextContent('no list')
  fail = false
  await button.click()
  await expect.element(page.getByRole('option').first()).toHaveTextContent('Choice 0')
})

test('Combo has the newer of its text and the labels it asked for', async () => {
  const ask = async () => [
    { value: '1', label: 'Rain' },
    { value: '2', label: 'Snow' },
  ]
  const page = await render(Combo, { value: '1', text: 'Rain', options: ask, label: 'Kind' })
  const button = page.getByRole('combobox')
  const name = () => button.element().getAttribute('aria-label')
  await button.click()
  await page.getByRole('option', { name: 'Snow' }).click()
  // The value can come before its text, which is that of the old value then
  await page.rerender({ value: '2' })
  expect(name()).toBe('Kind: Snow')
  await page.rerender({ text: 'Snow' })
  expect(name()).toBe('Kind: Snow')
  // Another editor renames it
  await page.rerender({ text: 'Hail' })
  expect(name()).toBe('Kind: Hail')
  await page.rerender({ value: '1', text: 'Rain' })
  expect(name()).toBe('Kind: Rain')
  await page.rerender({ value: '2', text: undefined })
  expect(name()).toBe('Kind: Snow')
})

test('ColorField shows while picking, applies at the end and takes back on Escape', async () => {
  const [oncommit, onlive, oncancel] = [vi.fn(), vi.fn(), vi.fn()]
  const value = { r: 1, g: 0, b: 0, a: 1 }
  const page = await render(ColorField<number>, {
    props: { value, target: 3, label: 'Tint', oncommit, onlive, oncancel },
  })
  const button = page.getByRole('button', { name: 'Tint: #FF0000' })
  await button.click()
  await page
    .getByRole('slider')
    .first()
    .click({ position: { x: 1, y: 1 } })
  await vi.waitFor(() => expect(onlive).toHaveBeenCalled())
  await userEvent.keyboard('{Escape}')
  expect(oncancel).toHaveBeenCalledExactlyOnceWith(3)
  expect(oncommit).not.toHaveBeenCalled()

  await button.click()
  await page.getByRole('textbox').fill('#00FF00')
  // Straight from the text to a click elsewhere
  document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
  expect(oncommit).toHaveBeenCalledExactlyOnceWith({ r: 0, g: 1, b: 0, a: 1 }, 3)
})
