import { defineConfig } from '@playwright/test'

const port = 1431

// The page of `pnpm build:e2e`, served by the real commands without a window. Build that program first; it is slow the
// first time: cargo build -p headless
export default defineConfig({
  testDir: 'e2e',
  forbidOnly: !!process.env.CI,
  reporter: 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM },
  },
  webServer: {
    command: `cargo run --locked -p headless -- --port ${port} --ui dist-e2e --demo`,
    url: `http://127.0.0.1:${port}`,
    timeout: 600_000,
  },
})
