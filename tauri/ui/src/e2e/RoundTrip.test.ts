import { expect, test } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import RoundTrip from './RoundTrip.svelte'

test('every kind of command through the mock', async () => {
  let opened = 0
  let value = 0
  let version = 0
  const change = (project: number | null, to: number) => {
    value = to
    version++
    const cause = { kind: 'Edit', history: { editor: 'test', view: 0 } } as const
    mock.emit({ kind: 'doc-changed', project: project!, cause, version, docs: [1], ids: 'All' })
  }
  const mock = mockBackend({
    'test/opened': () => opened,
    'test/count-opened': () => ++opened,
    'test/open': (start) => {
      value = start
      return 7
    },
    'test/number': () => ({ text: String(value), version, docs: [1] }),
    'test/set-number': ({ text }, { project }) => {
      if (!/^\d+$/.test(text)) throw new ApiError({ code: 'Invalid', message: `${text}?`, details: null })
      change(project, Number(text))
      return null
    },
    'test/add-slowly': async ({ amount }, { project, progress }) => {
      progress(0.5)
      await new Promise((resolve) => setTimeout(resolve, 20))
      change(project, value + amount)
      return value
    },
    'test/bytes': (count) => new ArrayBuffer(count),
  })

  const page = await render(RoundTrip)
  await expect.element(page.getByLabelText('Opened')).toHaveTextContent('0')
  await page.getByRole('button', { name: 'Open' }).click()
  await expect.element(page.getByLabelText('Number', { exact: true })).toHaveTextContent('5')
  await expect.element(page.getByLabelText('Opened')).toHaveTextContent('1')

  await page.getByLabelText('New number').fill('12')
  await page.getByRole('button', { name: 'Set' }).click()
  await expect.element(page.getByLabelText('Number', { exact: true })).toHaveTextContent('12')

  await page.getByLabelText('New number').fill('many')
  await page.getByRole('button', { name: 'Set' }).click()
  await expect.element(page.getByRole('alert')).toHaveTextContent('Invalid: many?')

  await page.getByRole('button', { name: 'Add slowly' }).click()
  await expect.element(page.getByLabelText('Sum')).toHaveTextContent('15')
  await expect.element(page.getByLabelText('Progress')).toHaveTextContent('0.5')
  await expect.element(page.getByLabelText('Number', { exact: true })).toHaveTextContent('15')

  await page.getByRole('button', { name: 'Bytes' }).click()
  await expect.element(page.getByLabelText('Size')).toHaveTextContent('300')
  expect(mock.calls.filter((call) => call.name === 'test/set-number').map((call) => call.project)).toEqual([7, 7])
})
