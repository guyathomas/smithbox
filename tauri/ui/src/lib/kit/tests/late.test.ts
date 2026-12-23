import { expect, onTestFinished, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, type Choice } from '$lib/api'
import { setTexts } from '..'
import Late from './Late.svelte'

setTexts({ KIT_Loading: 'Loading' })
const refused = () => new ApiError({ code: 'Invalid', message: 'refused', details: null })

function promised<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason: unknown) => void
  const promise = new Promise<T>((yes, no) => ([resolve, reject] = [yes, no]))
  return { promise, resolve, reject }
}

/** Failures that nothing on screen shows. */
function unhandled() {
  const seen = vi.fn()
  const see = (event: PromiseRejectionEvent) => {
    event.preventDefault()
    event.stopImmediatePropagation()
    seen(ApiError.from(event.reason).message)
  }
  addEventListener('unhandledrejection', see, true)
  onTestFinished(() => removeEventListener('unhandledrejection', see, true))
  return seen
}

test.for(['another object', 'nothing'])('Combo: a refusal that comes when it shows %s is not lost', async (now) => {
  const seen = unhandled()
  const answer = promised<void>()
  const page = await render(Late, {
    kind: 'combo',
    options: () => Promise.resolve([{ value: '1', label: 'One' }]),
    onselect: () => answer.promise,
  })
  await page.getByRole('combobox').click()
  await page.getByRole('option', { name: 'One' }).click()
  if (now === 'nothing') page.component.remove()
  else page.component.select(2)
  answer.reject(refused())
  await vi.waitFor(() => expect(seen).toHaveBeenCalledExactlyOnceWith('refused'))
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()
})

test('Combo: the choices of the object before are never offered', async () => {
  const asked: ReturnType<typeof promised<Choice[]>>[] = []
  const page = await render(Late, {
    kind: 'combo',
    options: () => {
      asked.push(promised())
      return asked.at(-1)!.promise
    },
  })
  const box = page.getByRole('combobox').first()
  await box.click()
  await box.click()
  page.component.select(2)
  await box.click()
  expect(asked).toHaveLength(2)
  asked[1]!.resolve([{ value: '2', label: 'New' }])
  await expect.element(page.getByRole('option', { name: 'New' })).toBeVisible()
  asked[0]!.resolve([{ value: '1', label: 'Old' }])
  await new Promise((resolve) => setTimeout(resolve, 50))
  await expect.element(page.getByRole('option', { name: 'New' })).toBeVisible()
  await userEvent.keyboard('{Escape}')
  // Nor while the new ones are on their way
  await box.click()
  await expect.element(page.getByText('Loading')).toBeVisible()
  await expect.element(page.getByRole('option', { name: 'New' })).not.toBeInTheDocument()
})

test('Checkbox: a tick on its way isn’t shown for another object', async () => {
  const page = await render(Late, { kind: 'check', onselect: () => new Promise(() => {}) })
  const box = page.getByRole('checkbox')
  await box.click()
  await expect.element(box).toBeChecked()
  page.component.select(2)
  await expect.element(box).not.toBeChecked()
})

test('ColorField: what is typed in the picker applies when all of it is removed', async () => {
  const oncolor = vi.fn()
  const page = await render(Late, { kind: 'color', oncolor })
  await page.getByRole('button', { name: /^Color/ }).click()
  await page.getByRole('textbox').fill('#FF0000')
  page.component.remove()
  await expect.element(page.getByText('gone')).toBeVisible()
  expect(oncolor).toHaveBeenCalledExactlyOnceWith({ r: 1, g: 0, b: 0, a: 1 }, 1)
})

test('a field that is disabled while it is typed in still applies', async () => {
  const ontext = vi.fn()
  const page = await render(Late, { kind: 'two', ontext })
  await page.getByLabelText('First').fill('a')
  page.component.disable()
  await expect.element(page.getByLabelText('First')).toBeDisabled()
  await page.getByLabelText('Second').fill('b')
  await userEvent.keyboard('{Enter}')
  expect(ontext.mock.calls).toEqual([
    ['a', 1],
    ['b', 2],
  ])
})
