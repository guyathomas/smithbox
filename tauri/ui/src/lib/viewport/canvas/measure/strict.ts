import { callApp } from '$lib/api'

/**
 * In the second window, whose browser checks which pages may reach this computer. Says whether the socket opens all the
 * same; the program adds whether the browser asked for a permission. It has no viewport, so the socket closes again when
 * it says so.
 */
export async function tryStrict(): Promise<string> {
  try {
    const { port } = await callApp('viewport/socket')
    const started = performance.now()
    const opened = await new Promise<boolean>((resolve) => {
      const socket = new WebSocket(`ws://127.0.0.1:${port}/`)
      socket.onopen = () => {
        resolve(true)
        socket.close()
      }
      socket.onerror = () => resolve(false)
      setTimeout(() => resolve(false), 10_000)
    })
    return `${opened ? 'works' : 'REFUSED'} after ${Math.round(performance.now() - started)} ms`
  } catch (error) {
    return `failed: ${error}`
  }
}
