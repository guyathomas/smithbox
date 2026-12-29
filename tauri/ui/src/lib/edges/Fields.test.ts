import { expect, test, vi } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Row } from '../../bindings/ed-maptools/ledges'
import { setTexts } from '$lib/kit'
import Fields from './Fields.svelte'

test('a ledge type picker keeps the entry and revision it opened on', async () => {
  setTexts({ MAP_EdgeEditor_Field_Type: 'Type', MAP_EdgeEditor_Type_Hug: 'Hug' })
  const row: Row = {
    kind: 'Hang',
    group: 7,
    a: [1, 0, 0],
    b: [3, 0, 0],
    pull: [0, 0, 0],
    pull_flag: 0,
    variation: 0,
    unknown: 0,
  }
  const stamp = { view: 0, revision: 12 }
  const edit = vi.fn(async () => {})
  const fields = await render(Fields, {
    file: { wire: null, params: false, picked: null },
    index: 0,
    stamp,
    row,
    edit,
  })
  await page.getByRole('combobox', { name: /^Type/ }).click()
  await fields.rerender({ index: 1, row: { ...row, group: 99 }, stamp: { view: 0, revision: 15 } })
  await page.getByRole('option', { name: 'Hug', exact: true }).click()
  expect(edit).toHaveBeenCalledExactlyOnceWith({ kind: 'Set', row: { ...row, kind: 'Hug' } }, stamp)
})
