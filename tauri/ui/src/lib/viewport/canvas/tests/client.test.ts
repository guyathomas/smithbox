import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { InputEvent, PictureArgs } from '../../../../bindings/sb-render/presenter'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { ViewportClient, type ClientOptions } from '../client'
import type { Picture } from '../picture'
import { encode, FakeSocket } from './samples'

const frame = () => new Promise(requestAnimationFrame)
const wheel = (steps: number): InputEvent => ({
  kind: 'wheel',
  steps,
  at: [0, 0],
  modifiers: { ctrl: false, shift: false, alt: false },
})

let clients: ViewportClient[] = []
let shown: Picture[] = []

function open(options: Partial<ClientOptions> = {}): ViewportClient {
  const client = new ViewportClient({ viewport: 3, paint: (picture) => shown.push(picture), ...options })
  clients.push(client)
  return client
}

function backend(handlers: MockHandlers = {}) {
  return mockBackend({ 'viewport/socket': () => ({ port: 1234, token: 'secret' }), ...handlers })
}

beforeEach(() => {
  FakeSocket.all = []
  FakeSocket.works = true
  shown = []
  vi.stubGlobal('WebSocket', FakeSocket)
})

afterEach(() => {
  clients.forEach((client) => client.close())
  clients = []
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

test('it says who it is and asks for as many pictures as may be on their way', async () => {
  backend()
  const client = open()
  client.resize(640, 480)
  await vi.waitFor(() => expect(FakeSocket.last.sent.length).toBe(3))
  const socket = FakeSocket.last
  expect(socket.url).toBe('ws://127.0.0.1:1234/')
  expect(socket.sent[0]).toEqual({ token: 'secret', viewport: 3, again: false })
  expect(socket.requests).toEqual([
    { size: [640, 480], pictures: 1, input: 0, events: [] },
    { size: [640, 480], pictures: 2, input: 0, events: [] },
  ])
  // Both may be there now, so nothing is said until one comes
  await frame()
  await frame()
  await frame()
  expect(socket.sent.length).toBe(3)

  socket.give({ number: 1 })
  expect(shown.map((picture) => picture.number)).toEqual([1])
  expect(socket.requests.at(-1)!.pictures).toBe(3)
  // At once after a frame of the screen, but not twice in one
  socket.give({ number: 2 })
  expect(socket.requests.length).toBe(3)
  await frame()
  await frame()
  expect(socket.requests.at(-1)!.pictures).toBe(4)
})

test('what the user does goes once per frame of the screen', async () => {
  backend()
  const client = open({ ahead: 1 })
  client.resize(10, 10)
  await vi.waitFor(() => expect(FakeSocket.last?.requests.length).toBe(1))
  const socket = FakeSocket.last
  await frame()
  expect([client.add(wheel(1)), client.add(wheel(2)), client.add({ kind: 'leave' })]).toEqual([1, 2, 3])
  client.resize(20, 10)
  client.resize(20, 10)
  expect(socket.requests.length).toBe(1)
  await vi.waitFor(() => expect(socket.requests.length).toBe(2))
  expect(socket.requests[1]).toEqual({
    size: [20, 10],
    pictures: 1,
    input: 3,
    events: [wheel(1), wheel(2), { kind: 'leave' }],
  })
  client.close()
  client.add(wheel(1))
  await frame()
  await frame()
  expect(socket.requests.length).toBe(2)
  expect(socket.readyState).toBe(3)
})

test('it comes back after the connection broke, but not for ever', async () => {
  backend()
  const ended = vi.fn()
  const client = open({ ended })
  client.resize(10, 10)
  await vi.waitFor(() => expect(FakeSocket.last?.requests.length).toBe(2))
  FakeSocket.last.give({ number: 1 })
  FakeSocket.last.give({ number: 2 })
  client.add(wheel(4))
  FakeSocket.last.end()
  await vi.waitFor(() => expect(FakeSocket.all.length).toBe(2))
  await vi.waitFor(() => expect(FakeSocket.last.requests.length).toBe(2))
  expect(FakeSocket.last.sent[0]).toEqual({ token: 'secret', viewport: 3, again: true })
  // The counts start again, but what the user did isn't lost
  expect(FakeSocket.last.requests[0]).toEqual({ size: [10, 10], pictures: 1, input: 1, events: [wheel(4)] })
  expect(ended).not.toHaveBeenCalled()

  // Refused each time
  const started = performance.now()
  while (!ended.mock.calls.length && performance.now() - started < 5000) {
    if (FakeSocket.last.readyState === 1) FakeSocket.last.end()
    await frame()
  }
  expect(ended).toHaveBeenCalledOnce()
  expect(FakeSocket.all.length).toBe(4)
})

test('without the socket it asks through commands', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  FakeSocket.works = false
  const seen: PictureArgs[] = []
  let ready = 0
  let given = 0
  backend({
    'viewport/picture': (args) => {
      seen.push(args)
      if (given >= Math.min(ready, args.request.pictures)) return new ArrayBuffer(0)
      given++
      return encode({ number: given, input: args.request.input, width: 5, height: 5, color: () => [1, 2, 3] })
    },
  })
  const client = open()
  client.resize(50, 40)
  await vi.waitFor(() => expect(client.kind).toBe('commands'))
  await vi.waitFor(() => expect(seen.length).toBeGreaterThan(3))
  expect(seen.map((args) => args.first).filter(Boolean)).toEqual([true])
  expect(seen[0]!.first).toBe(true)
  expect(shown).toEqual([])
  ready = 1
  await vi.waitFor(() => expect(shown.length).toBe(1))
  ready = 2
  const number = client.add(wheel(5))
  await vi.waitFor(() => expect(shown.length).toBe(2))
  expect(shown[1]!.input).toBe(number)
  expect(seen.flatMap((args) => args.request.events)).toEqual([wheel(5)])
  expect(seen.at(-1)!.request).toMatchObject({ size: [50, 40], input: 1 })
  // At rest it asks less and less
  await vi.waitFor(
    async () => {
      const before = seen.length
      await new Promise((resolve) => setTimeout(resolve, 300))
      expect(seen.length - before).toBeLessThan(6)
    },
    { timeout: 5000 },
  )
  client.close()
  const count = seen.length
  await new Promise((resolve) => setTimeout(resolve, 200))
  expect(seen.length).toBeLessThanOrEqual(count + 1)
})

test('a viewport that is gone ends', async () => {
  vi.spyOn(console, 'warn').mockImplementation(() => {})
  const refuse = () => {
    throw new ApiError({ code: 'NotFound', message: 'gone', details: null })
  }
  backend({ 'viewport/picture': refuse })
  const ended = vi.fn()
  open({ ended, only: 'commands' })
  await vi.waitFor(() => expect(ended).toHaveBeenCalledOnce(), { timeout: 5000 })
})
