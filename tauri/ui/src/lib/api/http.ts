import type { Event } from '../../bindings/contract'
import type { Call, Transport } from './transport'

/** To `headless`, which serves the page too. */
export function httpTransport(): Transport {
  async function post(path: string, call: Call): Promise<Response> {
    const response = await fetch(path, { method: 'POST', body: JSON.stringify(call) })
    if (response.status === 422) throw await response.json()
    if (!response.ok) throw new Error(`${path}: ${response.status} ${response.statusText}`)
    return response
  }
  return {
    call: async (call) => (await post('/api/call', call)).json(),
    bytes: async (call) => (await post('/api/bytes', call)).arrayBuffer(),
    listen: (event, missed) =>
      new Promise((resolve, reject) => {
        const source = new EventSource('/api/events')
        let opened = false
        source.onopen = () => {
          if (opened) missed()
          opened = true
          resolve()
        }
        source.onmessage = (message) => event(JSON.parse(message.data) as Event)
        source.onerror = () => {
          // Once it was open, the browser connects again by itself
          if (opened) return
          source.close()
          reject(new Error('/api/events: no connection'))
        }
      }),
  }
}
