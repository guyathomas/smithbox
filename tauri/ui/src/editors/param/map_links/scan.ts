import type { ProjectApi } from '$lib/api'
import { Job } from '$lib/shell'

const jobs = new Map<number, Job>()

/** The scan of all maps of a project for the objects that not every session has. Every panel shows the same one. */
export function scanOf(api: ProjectApi): Job {
  const job = jobs.get(api.id) ?? new Job()
  jobs.set(api.id, job)
  return job
}

export const startScan = (api: ProjectApi) =>
  void scanOf(api).run((options) => api.startTask('map/session-parts/scan', null, options))
