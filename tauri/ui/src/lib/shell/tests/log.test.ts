import { expect, test } from 'vitest'
import { addLine, clearLog, log } from '../log.svelte'

test('a full log takes in new lines quickly', () => {
  clearLog('warnings')
  for (let line = 0; line < 5000; line++) addLine('Error', `Line ${line}`)
  const start = performance.now()
  for (let line = 5000; line < 9000; line++) addLine('Error', `Line ${line}`)
  // Once it froze the page for many seconds
  expect(performance.now() - start).toBeLessThan(2000)
  expect(log.warnings.length).toBeGreaterThanOrEqual(5000)
  expect(log.warnings.length).toBeLessThanOrEqual(6000)
  expect(log.warnings.at(-1)?.text).toBe('Line 8999')
  clearLog('warnings')
})
