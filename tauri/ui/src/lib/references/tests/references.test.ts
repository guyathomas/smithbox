import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type { Link } from '..'
import Pick from './Pick.svelte'

setTexts({})

async function setup(link: Link, count = 100) {
  const onpick = vi.fn()
  const onclose = vi.fn()
  const mock = mockBackend({
    'references/choices': ({ link, search }) => {
      if (search === 'bad') throw new ApiError({ code: 'Invalid', message: 'a bad search', details: null })
      if (link.kind === 'Param' && !search) return []
      const all = Array.from({ length: count }, (_, at) => ({
        value: `${at}`,
        label: `${at}: Name`,
        help: `about ${at}`,
      }))
      return all.filter(({ label }) => label.includes(search))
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
  await vi.waitFor(() => expect(asked().at(-1)).toEqual({ link: effect, search: '42', exact: true }))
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
  await expect.element(page.getByRole('option', { name: '99: Name' })).toHaveAttribute('aria-selected', 'true')
  await userEvent.keyboard('{Home}{ArrowUp}')
  await expect.element(field).toHaveFocus()
  await userEvent.keyboard('{Enter}{ArrowDown}{Enter}')
  expect(onpick).toHaveBeenCalledExactlyOnceWith('1')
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
