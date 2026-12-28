import { ApiError, callApp } from '$lib/api'
import { sendForBytes } from '$lib/api/send'
import type { FrameRequest, PictureArgs, ViewportId } from '../../../bindings/sb-render/presenter'

/** Where the pictures of one viewport come from. */
export interface PictureSource {
  readonly kind: 'socket' | 'commands'
  request(request: FrameRequest): void
  close(): void
}

export interface Listener {
  picture(data: ArrayBuffer): void
  /** It ended without `close`: the viewport was closed, another page has it, or something broke. */
  ended(): void
}

export interface SourceOptions {
  /** Made up by whoever asks, so that Rust doesn't take others for it. */
  page: number
  only?: PictureSource['kind']
  /** This page had the viewport before. Then it doesn't take it from another one. */
  again?: boolean
}

/** How long the socket may take. The browser may be asking the user whether the page may reach this computer. */
const PATIENCE = 3000

/** Connects through the socket, or through commands when that can't be reached: slower, but never blank. */
export async function openSource(
  viewport: ViewportId,
  listener: Listener,
  { page, only, again = false }: SourceOptions,
) {
  if (only !== 'commands') {
    try {
      return await openSocket(viewport, listener, again)
    } catch (error) {
      if (only) throw error
      console.warn('The viewport gets its pictures the slow way', error)
    }
  }
  return openCommands(viewport, listener, again, page)
}

async function openSocket(viewport: ViewportId, listener: Listener, again: boolean): Promise<PictureSource> {
  const { port, token } = await callApp('viewport/socket')
  const socket = new WebSocket(`ws://127.0.0.1:${port}/`)
  socket.binaryType = 'arraybuffer'
  await new Promise<void>((resolve, reject) => {
    const refuse = (why: string) => {
      socket.close()
      reject(new Error(why))
    }
    const timer = setTimeout(() => refuse("the socket didn't open in time"), PATIENCE)
    socket.onopen = () => {
      clearTimeout(timer)
      resolve()
    }
    socket.onerror = () => {
      clearTimeout(timer)
      refuse("the socket can't be reached")
    }
  })
  socket.onopen = socket.onerror = null
  socket.send(JSON.stringify({ token, viewport, again }))
  socket.onmessage = (event: MessageEvent<ArrayBuffer>) => listener.picture(event.data)
  socket.onclose = () => listener.ended()
  return {
    kind: 'socket',
    request(request) {
      if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(request))
    },
    close() {
      socket.onclose = socket.onmessage = null
      socket.close()
    },
  }
}

/** While nothing comes it asks this often, in milliseconds. */
const IDLE = 100
const BUSY = 4
/** So many answers without a picture make it idle. */
const PATIENT_ANSWERS = 50
/** So many calls in a row may fail. */
const FAILURES = 5

function openCommands(viewport: ViewportId, listener: Listener, again: boolean, page: number): PictureSource {
  let first = true
  let closed = false
  let empty = 0
  let failures = 0
  let wake = () => {}
  let waiting: FrameRequest = { size: [0, 0], pictures: 0, input: 0, events: [] }

  async function run() {
    while (!closed) {
      const request = waiting
      waiting = { ...request, events: [] }
      const args: PictureArgs = { viewport, page, first, again, request }
      let data: ArrayBuffer | undefined
      try {
        data = await sendForBytes({ name: 'viewport/picture', project: null, args })
        first = false
        failures = 0
      } catch (error) {
        if (closed) return
        console.warn('A picture of the viewport could not be asked for', error)
        const isGone = error instanceof ApiError && error.code === 'NotFound'
        if (isGone || ++failures === FAILURES) return listener.ended()
        waiting = { ...waiting, events: [...request.events, ...waiting.events] }
        await new Promise((resolve) => setTimeout(resolve, IDLE))
        continue
      }
      if (closed) return
      empty = data.byteLength ? 0 : empty + 1
      if (data.byteLength) {
        try {
          listener.picture(data)
        } catch (error) {
          reportError(error)
        }
      }
      if (empty && !waiting.events.length) {
        await new Promise<void>((resolve) => {
          wake = resolve
          setTimeout(resolve, empty < PATIENT_ANSWERS ? BUSY : IDLE)
        })
      }
    }
  }

  void run()
  return {
    kind: 'commands',
    request(request) {
      waiting = { ...request, events: [...waiting.events, ...request.events] }
      empty = Math.min(empty, 1)
      wake()
    },
    close() {
      closed = true
      wake()
    },
  }
}
