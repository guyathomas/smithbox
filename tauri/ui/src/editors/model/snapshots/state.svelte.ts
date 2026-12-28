import { onEvent, type ProjectApi, type ProjectId, type Task } from '$lib/api'
import { Job } from '$lib/shell'
import type { SnapshotReport } from '../../../bindings/ed-model/snapshots'

/** Reading another tool, view or editor doesn't close the offscreen renderer. */
class Run {
  job = new Job<SnapshotReport>()
  result = $state.raw<SnapshotReport>()
  cancelled = $state(false)
  async start(api: ProjectApi) {
    if (this.job.running) return
    this.result = undefined
    this.cancelled = false
    let task: Task<SnapshotReport> | undefined
    const failure = await this.job.run((options) => (task = api.startTask('model/snapshots/run', undefined, options)))
    if (failure) return
    const value = await task?.done.catch(() => undefined)
    if (value) this.result = value
    else this.cancelled = true
  }
}

const runs = new Map<ProjectId, Run>()
let watching = false

export function snapshots(project: ProjectId) {
  if (!watching) {
    watching = true
    onEvent('projects-changed', ({ open }) => {
      for (const key of runs.keys()) if (!open.some((p) => p.id === key)) runs.delete(key)
    })
  }
  const run = runs.get(project) ?? new Run()
  runs.set(project, run)
  return run
}
