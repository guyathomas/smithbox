import type { Event, ProjectId } from '../../bindings/contract'
import { httpTransport } from './http'
import { tauriTransport } from './tauri'

export interface Call {
  name: string
  project: ProjectId | null
  args: unknown
}

/** The way to Rust. Failures are an `AppError` or anything else that can be thrown. */
export interface Transport {
  call(call: Call): Promise<unknown>
  bytes(call: Call): Promise<ArrayBuffer>
  /**
   * Resolves once every later event will arrive. `missed` is called after a gap, when events may have been lost.
   */
  listen(event: (event: Event) => void, missed: () => void): Promise<void>
}

let current: Transport | undefined
const changed = new Set<() => void>()

export function inWebview(): boolean {
  return '__TAURI_INTERNALS__' in globalThis
}

export function transport(): Transport {
  current ??= inWebview() ? tauriTransport() : httpTransport()
  return current
}

/** For the mock. Returns the one that was there. */
export function setTransport(next: Transport | undefined): Transport | undefined {
  const old = current
  current = next
  for (const tell of changed) tell()
  return old
}

export function onTransportChange(tell: () => void) {
  changed.add(tell)
}
