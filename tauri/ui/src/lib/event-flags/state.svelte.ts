import { ApiError, useProject } from '$lib/api'
import type { EventFlagState } from '../../bindings/sb-process/event_flags'

/** Before the first answer, and after one that failed, in milliseconds. */
const INTERVAL = 250

/**
 * The flags of the running game, read in turns for as long as the component is there. Nothing else says when they change.
 */
export function useEventFlags() {
  const api = useProject()
  let state = $state.raw<EventFlagState>()
  let error = $state.raw<ApiError>()

  /** An answer that was on its way for longer says less. */
  const see = (next: EventFlagState) => {
    if (!state || next.version >= state.version) state = next
    error = undefined
  }

  $effect(() => {
    let shown = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const turn = async () => {
      try {
        const next = await api.startTask('event-flags/poll').done
        if (!shown) return
        see(next)
        // There will never be more to see
        if (!next.supported || next.unavailable !== null) return
        timer = setTimeout(turn, Math.max(next.options.interval, 50))
      } catch (reason) {
        if (!shown) return
        error = ApiError.from(reason)
        timer = setTimeout(turn, INTERVAL * 8)
      }
    }
    void turn()
    return () => {
      shown = false
      clearTimeout(timer)
    }
  })

  return {
    get value() {
      return state
    },
    get error() {
      return error
    },
    /** Shows what a command answers, or why it failed. */
    async run(answer: Promise<EventFlagState>) {
      try {
        see(await answer)
      } catch (reason) {
        error = ApiError.from(reason)
      }
    },
  }
}
