import { SvelteMap } from 'svelte/reactivity'
import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { CutsceneChoice, CutscenePicture } from '../../../bindings/ed-cutscene/viewport'
import PickButton from './Pick.svelte'

type Choice = Extract<CutsceneChoice, { kind: 'Pick' }>
type State = Pick<CutscenePicture, 'picking' | 'picked' | 'pickRequest'>
const state = new SvelteMap<number, State>()
const choose = vi.fn(async (action: Choice) => {
  state.set(14, { picking: action.active ? action.for_tool : null, picked: null, pickRequest: action.request })
})
vi.mock('./live.svelte', () => ({
  useScene: () => ({
    get active() {
      return { id: 14, choose, picture: { ticket: 1, cut: 3, scenery: { collisions: [{}] }, ...state.get(14) } }
    },
  }),
}))

test('deselect, switching tools and hiding the owner release the position picker', async () => {
  const hit = vi.fn()
  const { container } = await render(PickButton, { tool: 'Place', cut: 3, onpick: hit })
  const button = page.getByRole('button')
  await button.click()
  await expect.element(button).toHaveAttribute('aria-pressed', 'true')
  const first = state.get(14)!
  // The viewport sent a miss. Keep waiting until Escape cancels it.
  state.set(14, { ...first, picked: { serial: 1, pick: 'Place', position: null } })
  await expect.element(page.getByRole('status')).toBeVisible()
  state.set(14, { ...first, picking: null })
  await expect.element(button).toHaveAttribute('aria-pressed', 'false')
  await button.click()
  const next = state.get(14)!
  state.set(14, { pickRequest: next.pickRequest + 1, picking: 'Actor', picked: null })
  await expect.element(button).toHaveAttribute('aria-pressed', 'false')
  await button.click()
  await expect.element(button).toHaveAttribute('aria-pressed', 'true')
  const current = state.get(14)!
  container.style.visibility = 'hidden'
  await expect
    .poll(() => choose.mock.lastCall?.[0])
    .toEqual({
      kind: 'Pick',
      for_tool: 'Place',
      request: current.pickRequest,
      active: false,
    })
  expect(hit).not.toHaveBeenCalled()
})
