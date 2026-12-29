import { Channel, invoke } from '@tauri-apps/api/core'
import type { Event } from '../../bindings/contract'
import type { Transport } from './transport'

/** Window-local commands shared with Frame Speed. Only used after Pointer Lock is denied. */
export async function viewportCursor(id: number, action: { start: [number, number] } | 'read' | 'stop') {
  return invoke<'relative' | { delta: [number, number] } | null>('viewport_cursor', { id, action })
}

/** The three commands of `tauri/app/src/commands.rs`. */
export function tauriTransport(): Transport {
  // A reconnect from this document keeps its panels. A replacement document cannot dispose of the old ones itself.
  const owner = Array.from(crypto.getRandomValues(new Uint32Array(2)))
  return {
    call: (call) => invoke('call', call.name.endsWith('/viewport/open') ? { call, owner } : { call }),
    bytes: (call) => invoke<ArrayBuffer>('bytes', { call }),
    listen: (event) => {
      const channel = new Channel<Event>()
      channel.onmessage = event
      return invoke('events', { channel, owner })
    },
  }
}
