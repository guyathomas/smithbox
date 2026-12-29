import { expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { projectApi } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { LuaBattleOptions, LuaBattleState } from '../../../bindings/ed-lua/battle'
import Picker from './Picker.svelte'

setTexts({})
const data = (stamp: number) => ({ stamp, character: 'c4300', cast: { target: null } }) as LuaBattleState
const page: LuaBattleOptions = {
  total: 1,
  items: [{ character: 'c4300', text: 'c4300 Knight', row: null, uses_goal: false }],
}

async function open() {
  const perform = vi.fn()
  const session = { api: projectApi(4231), perform }
  const { calls } = mockBackend({
    'settings/get': () => ({}),
    'lua/battle/choices': ({ stamp, filter }) =>
      stamp === 1 && !filter ? page : new Promise<LuaBattleOptions>(() => {}),
  })
  const screen = await render(Picker, { session, data: data(1), kind: 'Target' })
  const target = screen.getByRole('button', { name: 'LUA_Battle_Character_Target' })
  await target.click()
  const option = screen.getByRole('button', { name: 'c4300 Knight' })
  await expect.element(option).toBeVisible()
  const queries = () => calls.filter(({ name }) => name === 'lua/battle/choices').map(({ args }) => args)
  return { screen, target, option, perform, queries }
}

test('a filter sent on blur keeps the pressed battle choice clickable', async () => {
  const { screen, target, option, perform, queries } = await open()
  const search = screen.getByRole('textbox')
  await search.fill('c4300')
  // Between mouse down and click the search loses focus and sends its filter.
  search.element().blur()
  await expect.poll(() => queries().at(-1)).toMatchObject({ filter: 'c4300' })
  // A poll can also update the battle state without changing its stamp.
  await screen.rerender({ data: data(1) })
  await expect.element(option).toBeEnabled()
  await option.click()
  expect(perform).toHaveBeenCalledExactlyOnceWith({ kind: 'Target', name: 'c4300' })
  await expect.element(target).toHaveAttribute('aria-expanded', 'false')
})

test('a different battle never offers the previous battle’s choices while loading', async () => {
  const { screen, option, perform, queries } = await open()
  await screen.rerender({ data: data(2) })
  await expect.poll(() => queries().at(-1)).toMatchObject({ stamp: 2 })
  await expect.element(option).not.toBeInTheDocument()
  expect(perform).not.toHaveBeenCalled()
})
