import { ApiError, startAppTask } from '$lib/api'
import { addLine } from './log.svelte'

/**
 * For a failure that no panel shows: it becomes a line of the error log. What a command refused is said as it is; anything
 * else is a mistake in the page, which Rust writes down with a crash log.
 */
export function report(error: unknown, place = '') {
  if (error instanceof ApiError) {
    if (error.code !== 'Cancelled') addLine('Warning', error.message, error.details)
    return
  }
  void crash(error, place)
}

/** The path of the crash log, or null. */
export async function crash(error: unknown, place = ''): Promise<string | null> {
  const message = error instanceof Error ? error.message : String(error)
  const stack = error instanceof Error ? error.stack : undefined
  try {
    return await startAppTask('page/error', { place, message, ...(stack ? { stack } : {}) }).done
  } catch {
    addLine('Error', message, stack ?? null)
    return null
  }
}

/** Failures nobody has caught. */
export function reportAll(): () => void {
  const rejected = (event: PromiseRejectionEvent) => report(event.reason)
  const failed = (event: ErrorEvent) => {
    // A browser says so when a size observer had more to do than fits in one frame
    if (/ResizeObserver loop/.test(event.message)) return
    report(event.error ?? event.message)
  }
  addEventListener('unhandledrejection', rejected)
  addEventListener('error', failed)
  return () => {
    removeEventListener('unhandledrejection', rejected)
    removeEventListener('error', failed)
  }
}
