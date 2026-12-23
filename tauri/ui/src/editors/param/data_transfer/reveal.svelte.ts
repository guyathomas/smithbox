import { tick } from 'svelte'
import type { Attachment } from 'svelte/attachments'
import type { Job } from './state.svelte'

/** Scrolls to what came of a job when that changes, but not when the page is only shown again. */
export const reveal =
  (job: Job<unknown>): Attachment<HTMLElement> =>
  (element) => {
    let isNew = false
    $effect(() => {
      void [job.running, job.result, job.error]
      if (isNew) void tick().then(() => element.scrollIntoView({ block: 'nearest' }))
      isNew = true
    })
  }
