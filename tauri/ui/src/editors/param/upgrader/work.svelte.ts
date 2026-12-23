import { ApiError, type Event, type ProjectApi, type ProjectTasks, type Task } from '$lib/api'
import { shell } from '$lib/shell'

type Command = Extract<keyof ProjectTasks, `param/upgrade/${string}`>

/** What one of the tasks does. It goes on when the user opens another tool, so the shell is asked whether it still runs. */
export function workOf(api: ProjectApi, command: Command) {
  let waiting = $state(false)
  let error = $state.raw<unknown>()
  const task = $derived(shell.tasks.find((task) => task.project === api.id && task.command === command))

  return {
    get runs() {
      return waiting || !!task
    },
    get progress() {
      return task?.progress ?? null
    },
    get error() {
      return error
    },
    cancel() {
      if (task) shell.cancelTask(task.id)
    },
    /** Undefined when it failed or was cancelled. */
    async follow<R>(started: Task<R>): Promise<R | undefined> {
      waiting = true
      error = undefined
      try {
        return await started.done
      } catch (reason) {
        if (ApiError.from(reason).code !== 'Cancelled') error = reason
        return undefined
      } finally {
        waiting = false
      }
    },
  }
}

/** Whether a check, an upgrade or the making of a diff has ended, here or before this page was opened. */
export const hasEnded = (event: Event, project: number) =>
  event.kind === 'task' &&
  event.project === project &&
  event.command.startsWith('param/upgrade/') &&
  event.state !== 'Running' &&
  event.state !== 'Waiting'
