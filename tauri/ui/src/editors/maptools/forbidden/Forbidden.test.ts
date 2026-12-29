import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import type { Info, Request } from '../../../bindings/ed-maptools/forbidden'
import Panel from '../../map/Panel.test.svelte'
import Forbidden from './Forbidden.svelte'

function pause() {
  let resume!: () => void
  const pending = new Promise<void>((resolve) => (resume = resolve))
  return { pending, resume }
}

test('forbidden region actions wait for both the edit and the refreshed box revision', async () => {
  setTexts({ ...texts, MAP_MfrEditor_Size: 'Size', MAP_MfrEditor_Duplicate: 'Duplicate', MAP_MfrEditor_Frame: 'Frame' })
  const info: Info = {
    view: 0,
    revision: 12,
    maps: [[2, 'm10_00_00_00']],
    current: 2,
    selected: 0,
    document: {
      origin: [0, 0, 0],
      depth: 6,
      size: 128,
      modified: false,
      entries: [
        {
          kind: 1,
          cell: 0,
          center: [0, 0, 0],
          size: [4, 4, 4],
          rotation: [0, 0, 0],
          mirrored: false,
          outside: false,
        },
      ],
    },
    editing: false,
    placing: false,
    multi: false,
    missed: false,
    viewport: true,
    can_fit: false,
  }
  const edit = pause()
  const refresh = pause()
  let refreshing = false
  const calls: Request[] = []
  mockBackend({
    'settings/get': () => newSettings(),
    'map/forbidden/hover': () => null,
    'map/forbidden/hide': () => null,
    'map/forbidden/page': async () => {
      if (info.revision === 13) {
        refreshing = true
        await refresh.pending
      }
      return structuredClone(info)
    },
    'map/forbidden/edit': async (request) => {
      calls.push(request)
      if (request.action.kind === 'Size') {
        await edit.pending
        info.document!.entries[0]!.size = request.action.point
      }
      info.revision++
      return structuredClone(info)
    },
  })
  render(Panel, { of: Forbidden, project: 6271 })
  const size = page.getByRole('textbox', { name: 'Size X', exact: true })
  const duplicate = page.getByRole('button', { name: 'Duplicate', exact: true })
  const frame = page.getByRole('button', { name: 'Frame', exact: true })
  try {
    await expect.element(duplicate).toBeEnabled()
    await size.fill('8')
    await userEvent.keyboard('{Enter}')
    await vi.waitFor(() => expect(calls).toHaveLength(1))
    await expect.element(duplicate).toBeDisabled()
    await expect.element(frame).toBeDisabled()
    edit.resume()
    await vi.waitFor(() => expect(refreshing).toBe(true))
    await expect.element(duplicate).toBeDisabled()
    await expect.element(frame).toBeDisabled()
  } finally {
    edit.resume()
    refresh.resume()
  }
  await expect.element(duplicate).toBeEnabled()
  await expect.element(size).toHaveValue('8')
  await duplicate.click()
  await vi.waitFor(() =>
    expect(calls).toEqual([
      { view: 0, revision: 12, action: { kind: 'Size', point: [8, 4, 4] } },
      { view: 0, revision: 13, action: { kind: 'Duplicate' } },
    ]),
  )
})
