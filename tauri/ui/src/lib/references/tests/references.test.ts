import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { Link } from '..'
import Pick from './Pick.svelte'

setTexts({})

async function setup(link: Link, count = 100, wait: (search: string) => unknown = () => {}) {
  const onpick = vi.fn()
  const onclose = vi.fn()
  const mock = mockBackend({
    'references/choices': async ({ link, search, first, count: most }) => {
      await wait(search)
      if (search === 'bad') throw new ApiError({ code: 'Invalid', message: 'a bad search', details: null })
      if (link.kind === 'Param' && !search) return { choices: [], count: 0 }
      const all = Array.from({ length: count }, (_, at) => ({
        value: `${at}`,
        label: `${at}: Name`,
        help: `about ${at}`,
      }))
      const matches = all.filter(({ label }) => label.includes(search))
      return { choices: matches.slice(first, first + most), count: matches.length }
    },
  })
  const page = await render(Pick, { link, onpick, onclose })
  await page.getByRole('button', { name: 'Open' }).click()
  const asked = () => mock.calls.filter(({ name }) => name === 'references/choices').map(({ args }) => args)
  return { page, onpick, onclose, asked, field: page.getByRole('textbox') }
}

const effect: Link = { kind: 'Effect' }

test('a list is there at once, and a search makes it shorter', async () => {
  const { page, field, asked, onpick, onclose } = await setup(effect)
  await expect.element(page.getByRole('option', { name: '0: Name', exact: true })).toBeVisible()
  await expect.element(field).toHaveFocus()
  // Only those on screen exist
  expect(page.getByRole('option').elements().length).toBeLessThan(40)
  await userEvent.keyboard('42')
  await expect.element(page.getByRole('option')).toHaveTextContent('42: Name')
  await page.getByRole('checkbox').click()
  await vi.waitFor(() => expect(asked().at(-1)).toMatchObject({ link: effect, search: '42', exact: true }))
  await page.getByRole('option').click()
  expect(onpick).toHaveBeenCalledExactlyOnceWith('42')
  expect(onclose).toHaveBeenCalledOnce()
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
})

test('the keyboard is enough', async () => {
  const { page, field, onpick } = await setup(effect)
  await expect.element(page.getByRole('option').first()).toBeVisible()
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{ArrowDown}')
  await expect.element(page.getByRole('listbox')).toHaveFocus()
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{ArrowUp}{End}')
  const last = page.getByRole('option', { name: '99: Name' })
  await expect.element(last).toHaveAttribute('aria-selected', 'true')
  await expect.element(page.getByRole('listbox')).toHaveAttribute('aria-activedescendant', last.element().id)
  await userEvent.keyboard('{Home}{ArrowUp}')
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{Enter}{ArrowDown}{Enter}')
  expect(onpick).toHaveBeenCalledExactlyOnceWith('1')
})

test('Enter waits for the search that was typed', async () => {
  let answer = () => {}
  const wait = (search: string) => search && new Promise<void>((resolve) => (answer = resolve))
  const { page, field, asked, onpick, onclose } = await setup(effect, 100, wait)
  await expect.element(page.getByRole('option').first()).toBeVisible()
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('42{Enter}{Enter}')
  await vi.waitFor(() => expect(asked()).toHaveLength(2))
  expect(onpick).not.toHaveBeenCalled()
  answer()
  await expect.element(page.getByRole('listbox')).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  expect(onpick).toHaveBeenCalledExactlyOnceWith('42')
  expect(onclose).toHaveBeenCalledOnce()

  // Nothing is found: the search keeps the focus
  await page.getByRole('button', { name: 'Open' }).click()
  await expect.element(page.getByRole('option').first()).toBeVisible()
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('none{Enter}')
  await vi.waitFor(() => expect(asked().at(-1)).toMatchObject({ search: 'none' }))
  answer()
  await expect.element(page.getByText('KIT_No_Matches')).toBeVisible()
  await expect.element(field).toHaveFocus()

  // Also when the list had it already
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('option').first()).toBeVisible()
  await userEvent.keyboard('none{Tab}{Tab}')
  await vi.waitFor(() => expect(asked().at(-1)).toMatchObject({ search: 'none' }))
  page.getByRole('listbox').element().focus()
  answer()
  await expect.element(page.getByText('KIT_No_Matches')).toBeVisible()
  await expect.element(field).toHaveFocus()
})

test('a long list comes in parts', async () => {
  const { page, field, asked, onpick } = await setup(effect, 1000)
  await expect.element(page.getByRole('option').first()).toHaveAttribute('aria-setsize', '1000')
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{ArrowDown}{End}')
  await expect.element(page.getByRole('option', { name: '999: Name' })).toBeVisible()
  expect(asked().map((args) => (args as { first: number }).first)).toEqual([0, 800])
  await userEvent.keyboard('{Enter}')
  expect(onpick).toHaveBeenCalledExactlyOnceWith('999')
})

test('Escape closes it and picks nothing', async () => {
  const { page, field, onpick, onclose } = await setup(effect)
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()
  expect(onclose).toHaveBeenCalledOnce()
  expect(onpick).not.toHaveBeenCalled()
})

test('rows come with the first letter, and a search can be refused', async () => {
  const { page, field } = await setup({ kind: 'Param', params: [{ param: 'NpcParam', offset: 0, active: true }] })
  await expect.element(field).toHaveFocus()
  await expect.element(field).toHaveAttribute('placeholder', 'PARAM_FieldDecorator_ParamRef_EntrySearch_Hint')
  await expect.element(page.getByRole('checkbox')).not.toBeInTheDocument()
  await expect.element(page.getByText('KIT_No_Matches')).not.toBeInTheDocument()
  await userEvent.keyboard('7')
  await expect.element(page.getByRole('option').first()).toHaveTextContent('7: Name')
  await field.fill('none')
  await expect.element(page.getByText('KIT_No_Matches')).toBeVisible()
  await field.fill('bad')
  await expect.element(page.getByRole('alert')).toHaveTextContent('a bad search')
})
