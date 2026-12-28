import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

/** An isolated settings directory and an OS-assigned port for each editor workflow. */
export function startHeadless(data: string, demo = true) {
  const built = process.env.SMITHBOX_TEST_PREBUILT
  const executable = built ? '../target/debug/headless' : 'cargo'
  const args = built ? [] : ['run', '--locked', '-p', 'headless', '--']
  args.push('--port', '0', '--ui', 'dist-e2e')
  if (demo) args.push('--demo')
  args.push('--data', data)
  const program = spawn(executable, args, { stdio: ['ignore', 'pipe', 'inherit'] })
  // Observe close before reading stdout. The child may already have ended by the time a test tears down.
  const closed = new Promise<void>((resolve) => program.once('close', () => resolve()))
  const address = new Promise<string>((resolve, reject) => {
    program.once('error', reject)
    program.once('exit', (code, signal) => reject(new Error(`headless ended with ${signal ?? code}`)))
    const output = createInterface({ input: program.stdout })
    output.on('line', (line) => {
      if (line.startsWith('http://')) resolve(line.trim())
    })
  })
  return {
    address,
    stop() {
      if (program.pid && !program.killed && program.exitCode === null && program.signalCode === null) program.kill()
      return closed
    },
  }
}
