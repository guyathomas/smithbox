import { defineConfig } from '@playwright/test'

const port = Number(process.env.SMITHBOX_TEST_PORT ?? 1431)
const program = process.env.SMITHBOX_TEST_PREBUILT ? '../target/debug/headless' : 'cargo run --locked -p headless --'

// The page of `pnpm build:e2e`, served by the real commands without a window. Build that program first; it is slow the
// first time: cargo build -p headless
export default defineConfig({
  testDir: 'e2e',
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    // Without it, a click on what isn't there waits until the whole test runs out of time
    actionTimeout: 30_000,
    launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM },
  },
  webServer: {
    command: `${program} --port ${port} --ui dist-e2e --demo`,
    url: `http://127.0.0.1:${port}`,
    timeout: 600_000,
  },
})
