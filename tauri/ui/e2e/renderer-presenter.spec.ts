import { expect, test } from '@playwright/test'

// Pictures need a graphics card, so they are tested from Rust (crates/sb-render/tests/presenter.rs) and with a made-up
// socket (src/lib/viewport/canvas/tests). This is what neither shows: that a browser and the socket understand each other
test('the browser reaches the socket for pictures', async ({ page }) => {
  await page.goto('/e2e.html')
  const response = await page.request.post('/api/call', {
    data: { name: 'viewport/socket', project: null, args: null },
  })
  const { port, token } = (await response.json()) as { port: number; token: string }

  const connect = (hello: unknown) =>
    page.evaluate(
      ([port, hello]) =>
        new Promise<string[]>((resolve) => {
          const seen: string[] = []
          const socket = new WebSocket(`ws://127.0.0.1:${port}/`)
          socket.onopen = () => {
            seen.push('open')
            socket.send(JSON.stringify(hello))
          }
          socket.onmessage = () => seen.push('message')
          socket.onclose = () => resolve([...seen, 'close'])
        }),
      [port, hello] as const,
    )
  // Nothing is open here, so there is nothing to see with the right token either
  expect(await connect({ token: 'wrong', viewport: 1, again: false })).toEqual(['open', 'close'])
  expect(await connect({ token, viewport: 1, again: false })).toEqual(['open', 'close'])
})

test('another site does not reach the socket', async ({ page, context }) => {
  const response = await page.request.post('/api/call', {
    data: { name: 'viewport/socket', project: null, args: null },
  })
  const { port } = (await response.json()) as { port: number }
  await context.route('http://example.com/', (route) => route.fulfill({ contentType: 'text/html', body: '<p>Hi</p>' }))
  await page.goto('http://example.com/')
  const seen = await page.evaluate(
    (port) =>
      new Promise((resolve) => {
        const socket = new WebSocket(`ws://127.0.0.1:${port}/`)
        socket.onopen = () => resolve('open')
        socket.onerror = () => resolve('refused')
      }),
    port,
  )
  expect(seen).toBe('refused')
})
