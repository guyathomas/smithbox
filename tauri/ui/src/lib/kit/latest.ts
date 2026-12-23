/**
 * Runs `work` for the newest arguments only: while one run is on its way, later calls replace each other. For values that
 * change faster than Rust answers, as in a drag.
 */
export function latest<A extends unknown[]>(work: (...args: A) => unknown) {
  let next: A | undefined
  let running = false
  async function run() {
    if (running) return
    running = true
    try {
      while (next) {
        const args = next
        next = undefined
        await work(...args)
      }
    } finally {
      running = false
    }
  }
  return {
    call(...args: A) {
      next = args
      void run()
    },
    /** Drops the call that waits. Those that began go on. */
    clear() {
      next = undefined
    },
  }
}
