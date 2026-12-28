import { expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import { ApiError, callApp, onEvent, platform, projectApi, startAppTask, type DocId, type Event } from './index'
import { mockBackend } from './mock'
import ResourceTestScope from './ResourceTestScope.svelte'

const later = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

function docChanged(project: number, version: number, docs: DocId[] = [1]): Event {
  return { kind: 'doc-changed', project, cause: { kind: 'Replace' }, version, docs, ids: 'All' }
}

test('edits keep their order, and a query waits for the edits before it', async () => {
  const seen: string[] = []
  mockBackend({
    'test/set-number': async ({ text }) => {
      await later(text === 'slow' ? 30 : 0)
      seen.push(text)
      return null
    },
    'test/number': () => {
      seen.push('query')
      return { text: '', version: 0, docs: [] }
    },
  })
  const api = projectApi(1)
  const early = api.call('test/number')
  const calls = [
    api.call('test/set-number', { text: 'slow' }),
    api.call('test/set-number', { text: 'quick' }),
    api.call('test/number'),
  ]
  await Promise.all([early, ...calls])
  expect(seen).toEqual(['query', 'slow', 'quick', 'query'])
})

test('a failed edit stops nothing', async () => {
  mockBackend({
    'test/set-number': ({ text }) => {
      if (text === 'bad') throw new ApiError({ code: 'Refused', message: 'no', details: null })
      return null
    },
  })
  const api = projectApi(1)
  const bad = api.call('test/set-number', { text: 'bad' })
  const good = api.call('test/set-number', { text: 'good' })
  await expect(bad).rejects.toMatchObject({ code: 'Refused', message: 'no' })
  await expect(good).resolves.toBeNull()
})

test('a command without an answer fails', async () => {
  mockBackend()
  await expect(callApp('test/opened')).rejects.toThrow('no answer for "test/opened"')
  await expect(startAppTask('test/open', 1).done).rejects.toThrow('no answer for "test/open"')
})

test('the types know names, arguments and results', () => {
  mockBackend({ 'test/opened': () => 1 })
  const api = projectApi(1)
  const wrong = () => {
    // @ts-expect-error no such command
    void api.call('test/nothing')
    // @ts-expect-error the argument is an object
    void api.call('test/set-number', 5)
    // @ts-expect-error the argument is missing
    void api.call('test/set-number')
    // @ts-expect-error bytes come through bytes()
    void api.call('test/bytes', 1)
    // @ts-expect-error a command of the app
    void api.call('test/opened')
    // @ts-expect-error a task
    void api.call('test/add-slowly', { amount: 1, steps: 1 })
    // @ts-expect-error the result is a number
    mockBackend({ 'test/opened': () => 'one' })
  }
  expect(wrong).toBeTypeOf('function')
  void (callApp('test/opened') satisfies Promise<number>)
})

test('a task reports, and can be cancelled', async () => {
  mockBackend({
    'test/open': async (start, { progress }) => {
      progress(0.25, 'reading')
      await later(10)
      return start + 1
    },
  })
  const onprogress = vi.fn()
  await expect(startAppTask('test/open', 4, { onprogress }).done).resolves.toBe(5)
  expect(onprogress).toHaveBeenCalledWith(expect.objectContaining({ progress: 0.25, message: 'reading' }))

  mockBackend({ 'test/open': () => new Promise(() => {}) })
  const task = startAppTask('test/open', 4)
  void task.cancel()
  await expect(task.done).rejects.toMatchObject({ code: 'Cancelled' })
})

test('events reach their handlers until they are removed', async () => {
  const mock = mockBackend()
  const handle = vi.fn()
  const stop = onEvent('navigate', handle)
  const navigate: Event = { kind: 'navigate', project: 1, command: 'param/back' }
  mock.emit(navigate)
  mock.emit({ kind: 'locale-changed' })
  stop()
  mock.emit(navigate)
  expect(handle.mock.calls).toEqual([[navigate]])
})

test('dialogs of the system', async () => {
  const mock = mockBackend({ 'platform/pick-folder': () => 'C:\\Games', 'platform/confirm': () => false })
  await expect(platform.pickFolder({ title: 'Where?' })).resolves.toBe('C:\\Games')
  await expect(platform.confirm({ text: 'Sure?' })).resolves.toBe(false)
  expect(mock.calls[0]).toEqual({ name: 'platform/pick-folder', project: null, args: { title: 'Where?' } })
})

test('a resource follows its document and what it reads', async () => {
  let [text, version] = ['a', 1]
  const mock = mockBackend({ 'test/number': () => ({ text, version, docs: [1] }) })
  const page = await render(ResourceTestScope, { project: 1 })
  const output = page.getByRole('status')
  await expect.element(output).toHaveTextContent('a+0')
  await page.rerender({ add: 2 })
  await expect.element(output).toHaveTextContent('a+2')
  ;[text, version] = ['b', 2]
  const before = mock.calls.length
  mock.emit(docChanged(2, 2))
  mock.emit(docChanged(1, 2, [9]))
  await later(20)
  expect(mock.calls.length, 'neither its project nor its document').toBe(before)
  mock.emit(docChanged(1, 2))
  await expect.element(output).toHaveTextContent('b+2')
})

test('a resource drops an answer that is older than an event', async () => {
  let answers: (() => void)[] = []
  let [text, version] = ['old', 1]
  const mock = mockBackend({
    'test/number': () => {
      const answer = { text, version, docs: [1] }
      return new Promise((resolve) => answers.push(() => resolve(answer)))
    },
  })
  const release = async () => {
    await vi.waitFor(() => expect(answers.length).toBeGreaterThan(0))
    answers.splice(0).forEach((answer) => answer())
  }
  const page = await render(ResourceTestScope, { project: 1 })
  const output = page.getByRole('status')
  await later(20)
  ;[text, version] = ['new', 5]
  for (let i = 0; i < 3; i++) mock.emit(docChanged(1, 5))
  const before = mock.calls.length
  await release()
  await later(20)
  expect(output.element().textContent).toBe('')
  expect(mock.calls.length, 'one request for three events').toBe(before + 1)
  await release()
  await expect.element(output).toHaveTextContent('new+0')
})

test.each([false, true])('a document can change while switching to it, with a custom filter %s', async (custom) => {
  const mock = mockBackend({ 'test/number': () => ({ text: 'first', version: 1, docs: [1] }) })
  const page = await render(ResourceTestScope, { project: 1, custom })
  const output = page.getByRole('status')
  await expect.element(output).toHaveTextContent('first+0')
  let reply: (() => void) | undefined
  mock.use({
    'test/number': () =>
      new Promise((resolve) => {
        reply = () => resolve({ text: 'stale', version: 2, docs: [2] })
      }),
  })
  await page.rerender({ add: 1 })
  await vi.waitFor(() => expect(reply).toBeDefined())
  mock.use({ 'test/number': () => ({ text: 'updated', version: 5, docs: [2] }) })
  const before = mock.calls.length
  mock.emit(docChanged(1, 3, [2]))
  mock.emit(docChanged(1, 5, [2]))
  mock.emit(docChanged(1, 9, [7]))
  mock.emit(docChanged(2, 10, [2]))
  reply!()
  await expect.element(output).toHaveTextContent('updated+1')
  expect(mock.calls).toHaveLength(before + 1)
})

test('a burst of changes during a slow switch leads to just one more request', async () => {
  const mock = mockBackend({ 'test/number': () => ({ text: 'first', version: 1, docs: [1] }) })
  const page = await render(ResourceTestScope, { project: 1 })
  const output = page.getByRole('status')
  await expect.element(output).toHaveTextContent('first+0')
  let reply: (() => void) | undefined
  mock.use({
    'test/number': () =>
      new Promise((resolve) => {
        reply = () => resolve({ text: 'stale', version: 2, docs: [2] })
      }),
  })
  await page.rerender({ add: 2 })
  await vi.waitFor(() => expect(reply).toBeDefined())
  mock.use({ 'test/number': () => ({ text: 'updated', version: 400, docs: [2] }) })
  const before = mock.calls.length
  for (let i = 0; i < 300; i++) mock.emit(docChanged(1, 3 + i, [7]))
  mock.emit(docChanged(1, 400, [2]))
  reply!()
  await expect.element(output).toHaveTextContent('updated+2')
  expect(mock.calls).toHaveLength(before + 1)
})

test('a resource shows why it failed, then the next answer', async () => {
  const mock = mockBackend({
    'test/number': () => {
      throw new ApiError({ code: 'NotFound', message: 'gone', details: null })
    },
  })
  const page = await render(ResourceTestScope, { project: 1 })
  await expect.element(page.getByRole('status')).toHaveTextContent('NotFound')
  mock.use({ 'test/number': () => ({ text: 'back', version: 1, docs: [] }) })
  mock.emit(docChanged(1, 1))
  await expect.element(page.getByRole('status')).toHaveTextContent('back+0')
})
