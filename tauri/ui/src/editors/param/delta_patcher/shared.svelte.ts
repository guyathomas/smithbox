import { ApiError, type ProjectApi, type ProjectId, type Task, type TaskInfo, type TaskOptions } from '$lib/api'
import { confirm, t } from '$lib/kit'
import { report } from '$lib/shell'
import type { ExportParams, ExportRows, ImportMode, PatchPreview } from '../../../bindings/ed-param/delta_patcher'

/** What the tool is set to. It stays while another tool is shown. */
export class Form {
  tab = $state('import')
  mode = $state<ImportMode>('Conditional')
  /** The headings of the list that the user closed. */
  closed = $state.raw<number[]>([])
  name = $state('')
  tag = $state('')
  params = $state<ExportParams>('Selected')
  rows = $state<ExportRows>('Selected')
}

const forms = new Map<ProjectId, Form>()

export function formOf(project: ProjectId): Form {
  const form = forms.get(project) ?? new Form()
  forms.set(project, form)
  return form
}

export const failedAs = (error: unknown, code: ApiError['code']): error is ApiError =>
  error instanceof ApiError && error.code === code

/** What a page of the tool does: one task after another, with the progress of the one that runs, and the patch it shows. */
export class Worker {
  /** Only of a task that takes a while. */
  progress = $state.raw<TaskInfo>()
  /** Why the last `attempt` failed. */
  error = $state.raw<unknown>()
  /** The patch in the dialog. */
  shown = $state.raw<PatchPreview>()
  cancel = () => {}
  #api: ProjectApi
  #last = Promise.resolve()
  #isOver = false

  constructor(api: ProjectApi) {
    this.#api = api
  }

  async run<T>(start: (options: TaskOptions) => Task<T>): Promise<T> {
    const began = performance.now()
    // One that is over before it can be read isn't worth a flash
    const onprogress = (info: TaskInfo) => {
      if (performance.now() - began > 250) this.progress = info
    }
    const task = start({ onprogress })
    this.cancel = () => void task.cancel().catch(report)
    try {
      return await task.done
    } finally {
      this.progress = undefined
      this.cancel = () => {}
    }
  }

  /** Shows the patch that a task reads or makes. */
  async show(start: (options: TaskOptions) => Task<PatchPreview>) {
    this.shown = await this.run(start)
    if (this.#isOver) this.close()
  }

  close() {
    const preview = this.shown?.preview
    this.shown = undefined
    // Rust has done it already when the patch was applied, or when the project was closed
    if (preview !== undefined) this.#api.startTask('param/delta/preview/close', { preview }).done.catch(() => {})
  }

  /** For when the page goes, which it can do while a patch is read. */
  end() {
    this.#isOver = true
    this.cancel()
    this.close()
  }

  /** After what was begun before. */
  attempt(act: () => Promise<unknown>): Promise<void> {
    this.#last = this.#last.then(async () => {
      if (this.#isOver) return
      this.error = undefined
      try {
        await act()
      } catch (reason) {
        if (!failedAs(reason, 'Cancelled')) this.error = reason
      }
    })
    return this.#last
  }
}

/** Asks before a file is overwritten: Rust says when there is one. Undefined when it shall stay. */
export async function overwriting<T>(write: (overwrite: boolean) => Promise<T>): Promise<T | undefined> {
  try {
    return await write(false)
  } catch (error) {
    if (!failedAs(error, 'Conflict')) throw error
    const title = t('PARAM_DeltaPatcher_Export_Modal_Name')
    const accept = t('PARAM_DeltaPatcher_Overwrite')
    return (await confirm({ title, text: error.message, accept, danger: true })) ? write(true) : undefined
  }
}
