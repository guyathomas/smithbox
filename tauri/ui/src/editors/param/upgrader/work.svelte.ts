import { ApiError, type Event, type ProjectApi, type ProjectTasks, type Task } from '$lib/api'
import { report, shell } from '$lib/shell'

type Command = Extract<keyof ProjectTasks, `param/upgrade/${string}`>

/**
 * What one of the tasks does. It goes on when the user opens another tool, so the shell is asked whether it still runs. How
 * it ended, also why it failed, is in the answer of `param/upgrade`.
 */
export function workOf(api: ProjectApi, command: Command) {
  let waiting = $state(false)
  const task = $derived(shell.tasks.find((task) => task.project === api.id && task.command === command))

  return {
    get runs() {
      return waiting || !!task
    },
    get progress() {
      return task?.progress ?? null
    },
    cancel() {
      if (task) shell.cancelTask(task.id)
    },
    async follow(started: Task<null>) {
      waiting = true
      try {
        await started.done
      } catch (error) {
        // A fault that ended it before it could keep anything
        if (ApiError.from(error).code === 'Internal') report(error)
      }
      waiting = false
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
