import type { Event } from '../../bindings/contract'
import { ApiError } from './error'
import { onTransportChange, transport } from './transport'

type Kind = Event['kind']
export type EventOf<K extends Kind> = Extract<Event, { kind: K }>

const handlers = new Set<(event: Event) => void>()
const gaps = new Set<() => void>()
let connection: Promise<void> | undefined
let open = false

onTransportChange(() => {
  connection = undefined
  open = false
})

/** Resolves once every later event will arrive. A handler alone also starts the connection. */
export function connected(): Promise<void> {
  connection ??= transport()
    .listen(
      (event) => [...handlers].forEach((handle) => handle(event)),
      () => [...gaps].forEach((handle) => handle()),
    )
    .then(
      () => {
        open = true
      },
      (error: unknown) => {
        connection = undefined
        throw ApiError.from(error)
      },
    )
  return connection
}

export const isConnected = () => open

/**
 * Calls `handle` for each event of a kind until the function it returns is called:
 * `$effect(() => onEvent('log', (line) => ...))`.
 */
export function onEvent<K extends Kind>(kind: K, handle: (event: EventOf<K>) => void): () => void {
  return onAnyEvent((event) => {
    if (event.kind === kind) handle(event as EventOf<K>)
  })
}

export function onAnyEvent(handle: (event: Event) => void): () => void {
  handlers.add(handle)
  connected().catch(() => {})
  return () => handlers.delete(handle)
}

/** After a gap in the connection events may be missing: whoever keeps something asks for it again. */
export function onMissedEvents(handle: () => void): () => void {
  gaps.add(handle)
  return () => gaps.delete(handle)
}
