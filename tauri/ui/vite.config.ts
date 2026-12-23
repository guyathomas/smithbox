import { readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { playwright } from '@vitest/browser-playwright'
import { defineConfig } from 'vitest/config'

const at = (path: string) => fileURLToPath(new URL(path, import.meta.url))
// Pages for tests and for looking at components, such as e2e.html, are only in the test build
const testPages = () => readdirSync(at('.')).filter((name) => name.endsWith('.html'))
const fonts = at('../../src/Smithbox.Data/Assets/Fonts')
// For the tests and the gallery of the kit: the real themes and texts
const assets = [at('../../src/Smithbox.Data/Assets'), at('../assets')]

export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  resolve: {
    alias: {
      $lib: at('src/lib'),
      // The C# program's own fonts, with its icons. In a sparse checkout the folder has to be added
      $fonts: fonts,
    },
  },
  build: {
    // WebView2 keeps itself up to date; WebKit is that of the system
    target: ['chrome120', 'safari17'],
    rollupOptions: {
      input: (mode === 'e2e' ? testPages() : ['index.html']).map(at),
    },
  },
  // Found up front: one found while tests run makes Vite reload, and the tests that load then fail
  optimizeDeps: {
    include: [
      '@codemirror/autocomplete',
      '@codemirror/commands',
      '@codemirror/language',
      '@codemirror/state',
      '@codemirror/view',
      '@tanstack/virtual-core',
      '@tauri-apps/api/core',
      'dockview-core',
    ],
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    fs: { allow: [at('.'), ...assets] },
    // cargo run -p headless
    proxy: { '/api': 'http://127.0.0.1:1430' },
  },
  test: {
    include: ['src/**/*.test.ts'],
    browser: {
      enabled: true,
      headless: true,
      screenshotFailures: false,
      provider: playwright({ launchOptions: { executablePath: process.env.PLAYWRIGHT_CHROMIUM } }),
      instances: [{ browser: 'chromium' }],
    },
  },
}))
