import { callApp } from '$lib/api'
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
  { only, again = false }: SourceOptions = {},
) {
  if (only !== 'commands') {
    try {
      return await openSocket(viewport, listener, again)
    } catch (error) {
      if (only) throw error
      console.warn('The viewport gets its pictures the slow way', error)
    }
  }
  return openCommands(viewport, listener, again)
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
  socket.send(JSON.stringify({ token, viewport, again }))
  socket.onerror = null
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

function openCommands(viewport: ViewportId, listener: Listener, again: boolean): PictureSource {
  const page = crypto.getRandomValues(new Uint32Array(1))[0]!
  let first = true
  let closed = false
  let empty = 0
  let wake = () => {}
  let waiting: FrameRequest = { size: [0, 0], pictures: 0, input: 0, events: [] }

  async function run() {
    while (!closed) {
      const request = waiting
      waiting = { ...request, events: [] }
      const args: PictureArgs = { viewport, page, first, again, request }
      first = false
      try {
        const data = await sendForBytes({ name: 'viewport/picture', project: null, args })
        if (closed) return
        empty = data.byteLength ? 0 : empty + 1
        if (data.byteLength) listener.picture(data)
      } catch {
        if (!closed) listener.ended()
        return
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
