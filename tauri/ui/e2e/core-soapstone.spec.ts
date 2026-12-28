import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { startHeadless } from './headless'

test('the local listener requires a separate opt-in and remembers when access is revoked', async ({ page }) => {
  test.setTimeout(300_000)
  const folder = mkdtempSync(join(tmpdir(), 'soapstone-ui-'))
  const { address, stop } = startHeadless(folder, false)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  const saved = () => {
    const path = join(folder, 'Configuration', 'Startup.json')
    return existsSync(path) ? JSON.parse(readFileSync(path, 'utf8')).System_Allow_Soapstone_Clients : undefined
  }
  try {
    await page.goto((await address) + '/index.html')
    const settings = page.getByRole('button', { name: 'Settings', exact: true })
    const access = page.getByRole('checkbox', { name: 'Allow local tools to read and edit through Soapstone' })
    await settings.click()
    await expect(page.getByText('Soapstone is off')).toBeVisible()
    await expect(access).not.toBeChecked()
    await access.click()
    await expect(access).toBeChecked()
    // Another Smithbox instance can already own the well-known port.
    const started = page.getByText('Listening on 127.0.0.1 at port 22720')
    const retry = page.getByRole('button', { name: 'Try starting Soapstone again' })
    await expect(started.or(retry)).toBeVisible({ timeout: 30000 })
    await expect.poll(saved, { timeout: 30000 }).toBe(true)
    await access.click()
    await expect(page.getByText('Soapstone is off')).toBeVisible()
    await expect.poll(saved, { timeout: 30000 }).toBe(false)
    await page.reload()
    await settings.click()
    await expect(access).not.toBeChecked()
    await expect(page.getByText('Soapstone is off')).toBeVisible()
    expect(errors).toEqual([])
  } finally {
    await stop()
    rmSync(folder, { recursive: true, force: true })
  }
})
