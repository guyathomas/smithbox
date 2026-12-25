import { expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import Page from './Page.test.svelte'

/** What Rust answers for an icon of one colour. */
function answer(width: number, height: number, color: number[], about: string) {
  const text = new TextEncoder().encode(about)
  const bytes = new Uint8Array(8 + width * height * 4 + text.length)
  new DataView(bytes.buffer).setUint32(0, width, true)
  new DataView(bytes.buffer).setUint32(4, height, true)
  for (let at = 0; at < width * height; at++) bytes.set(color, 8 + at * 4)
  bytes.set(text, 8 + width * height * 4)
  return bytes.buffer
}

const data = (id: number, scale = 2) => ({ of: { group: 'Item', prefixes: ['MENU_ItemIcon_'], id }, scale })

test('an icon is shown in its scale and follows the number and the files', async () => {
  let version = '1'
  let color = [255, 0, 0, 255]
  const mock = mockBackend({
    'texture/icon/version': () => version,
    'texture/icon/picture': ({ id }) => (id === 7 ? answer(8, 4, color, 'Sheet: SB_Icon_00') : new ArrayBuffer(0)),
  })
  const asked = () => mock.calls.filter(({ name }) => name === 'texture/icon/picture').length
  const page = await render(Page, { data: data(7) })
  const icon = page.getByRole('img', { name: 'Sheet: SB_Icon_00' })
  await expect.element(icon).toBeVisible()
  const canvas = () => icon.element().querySelector('canvas')!
  const pixel = () => [...canvas().getContext('2d')!.getImageData(7, 3, 1, 1).data]
  expect([canvas().offsetWidth, canvas().offsetHeight]).toEqual([16, 8])
  await vi.waitFor(() => expect(pixel()).toEqual([255, 0, 0, 255]))

  // The grid answers anew after each edit
  await page.rerender({ data: data(7) })
  mock.emit({ kind: 'doc-changed', project: 1, docs: [3], version: 2, origin: null } as never)
  await vi.waitFor(() => expect(mock.calls.filter(({ name }) => name === 'texture/icon/version').length).toBe(2))
  expect(asked()).toBe(1)

  version = '2'
  color = [0, 255, 0, 255]
  mock.emit({ kind: 'textures-saved', project: 1, files: [] } as never)
  await vi.waitFor(() => expect(pixel()).toEqual([0, 255, 0, 255]))

  await page.rerender({ data: data(8) })
  await vi.waitFor(() => expect(page.getByRole('img').query()).toBeNull())
})

test('why an icon could not be read is said', async () => {
  mockBackend({
    'texture/icon/version': () => '1',
    'texture/icon/picture': () => {
      throw new ApiError({ code: 'Internal', message: 'The sheet is broken', details: null } as never)
    },
  })
  const page = await render(Page, { data: data(7) })
  await expect.element(page.getByRole('alert')).toHaveTextContent('The sheet is broken')
})
