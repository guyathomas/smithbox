import { ApiError, platform, startAppTask, type Task } from '$lib/api'
import { confirm } from '$lib/kit'
import type {
  LoadedRelease,
  ReviewedProject,
  ReleasePlan,
  ReleaseProject,
  ReleaseScan,
  ReleaseSettings,
} from '../../../bindings/ed-project/release'
import { label, size } from './contents'

/** One instance for the selected project, whether open or closed. */
export class Release {
  readonly #project: ReleaseProject
  #outputRevision = 0
  plan = $state.raw<ReleasePlan>()
  settings = $state.raw<ReleaseSettings>()
  list = $state.raw<ReleaseScan>()
  error = $state.raw<ApiError>()
  result = $state('')
  created = $state('')
  saving = $state(0)
  saveFailed = $state(false)
  scanning = $state(false)
  building = $state(false)
  confirming = $state(false)
  progress = $state<number | null>(null)
  #pending = Promise.resolve()
  #reader?: Task<ReleaseScan>
  #writer?: Task<ReleasePlan>
  #loading = $state.raw<Task<LoadedRelease>>()
  #review?: ReviewedProject
  #saved?: ReleaseSettings
  #closed = false

  constructor(project: ReleaseProject) {
    this.#project = project
  }

  get locked() {
    return !!this.#loading || this.building || this.confirming
  }

  dispose() {
    this.#closed = true
    void this.cancel()
  }

  async browse() {
    if (this.#closed || !this.settings || this.locked) return
    // A blur can save and normalize the settings while the folder dialog
    // is open. Only a newer choice or a reload supersedes this request.
    const choice = ++this.#outputRevision
    const folder = await platform.pickFolder({ title: label('Dialog_Select_Output_Folder'), place: 'project-release' })
    if (folder && choice === this.#outputRevision) await this.change({ OutputFolder: folder })
  }

  async cancel() {
    // A worker may have sent its answer before receiving the cancellation.
    // Detach reads immediately. A committed ZIP must still be reported.
    const reads = [this.#reader, this.#loading]
    if (this.#reader || this.#loading) this.result = label('Cancelled')
    this.#reader = this.#loading = undefined
    this.scanning = false
    try {
      await Promise.all([this.#writer?.cancel(), ...reads.map((task) => task?.cancel())])
    } catch (e) {
      this.error = ApiError.from(e)
    }
  }

  #fail(e: unknown) {
    const error = ApiError.from(e)
    if (error.code === 'Cancelled') this.result = label('Cancelled')
    else this.error = error
  }

  async refresh() {
    if (this.#closed || this.saving || this.confirming || this.building || this.scanning) return
    this.scanning = true
    this.error = undefined
    this.result = this.created = ''
    this.list = undefined
    this.#review = undefined
    this.plan = this.settings = undefined
    this.#outputRevision++
    const loading = startAppTask('project/release/load', this.#project)
    this.#loading = loading
    try {
      const { info, folderVersion } = await loading.done
      if (this.#closed || this.#loading !== loading) return
      this.#loading = undefined
      this.#review = { project: this.#project, folderVersion }
      this.plan = 'Ready' in info ? info.Ready : undefined
      this.#saved = 'Ready' in info ? info.Ready.settings : info.Unavailable.settings
      this.settings = this.#saved
      this.saveFailed = 'Unavailable' in info
      if ('Unavailable' in info) this.#fail(info.Unavailable.error)
    } catch (e) {
      if (this.#loading === loading) {
        this.#loading = undefined
        this.scanning = false
        this.#fail(e)
      }
      return
    }
    await this.#scan()
  }

  async #scan() {
    if (!this.#review) return
    const reader = startAppTask('project/release/scan', this.#review)
    this.#reader = reader
    this.scanning = true
    this.list = undefined
    try {
      const list = await reader.done
      if (this.#reader === reader && !this.#closed) this.list = list
    } catch (e) {
      if (this.#reader === reader) this.#fail(e)
    } finally {
      if (this.#reader === reader) {
        this.scanning = false
        this.#reader = undefined
      }
    }
  }

  // A blur and a click can arrive during the same write. Save in order and use the actual
  // stored settings as the base of the next edit, including the previous path normalization.
  change(patch: Partial<ReleaseSettings>) {
    const review = this.#review
    if (this.#closed || !review || !this.settings || this.locked) return
    const next = { ...this.settings, ...patch }
    if (patch.OutputFolder !== undefined) this.#outputRevision++
    this.settings = next
    this.created = this.result = ''
    if (patch.ExcludePatterns) {
      this.list = undefined
      const previous = this.#reader
      this.#reader = undefined
      this.scanning = false
      if (previous) void previous.cancel().catch((e) => this.#fail(e))
    }
    this.saving++
    this.#pending = this.#pending.then(async () => {
      try {
        const plan = await startAppTask('project/release/configure', {
          review,
          change: { before: this.#saved!, after: next },
        }).done
        this.#saved = plan.settings
        this.plan = plan
        if (this.settings === next) this.settings = plan.settings
        this.saveFailed = false
        this.error = undefined
        if (!this.#closed && this.saving === 1 && !this.list && !this.#reader) void this.#scan()
      } catch (e) {
        this.saveFailed = true
        this.#fail(e)
      } finally {
        this.saving--
      }
    })
    return this.#pending
  }

  async create() {
    if (this.confirming || this.building) return
    this.confirming = true
    this.result = this.created = ''
    try {
      await this.#pending
      if (this.#closed || !this.#review || !this.plan || this.saveFailed || !this.list?.included.length) return
      this.error = undefined
      const target = this.plan.target
      const ask = (key: string) =>
        confirm({ title: label('Create'), text: label(key, target), accept: label('Create'), danger: true })
      if (this.plan.inside && !(await ask('Dialog_Inside_Project'))) return
      if (this.#closed || (this.plan.exists && !(await ask('Dialog_Overwrite')))) return
      if (this.#closed) return
      this.building = true
      this.progress = null
      this.#writer = startAppTask(
        'project/release/create',
        {
          review: this.#review,
          request: {
            planVersion: this.plan.version,
            scanVersion: this.list.version,
            allowInside: this.plan.inside,
            overwrite: this.plan.exists,
          },
        },
        { onprogress: (info) => (this.progress = info.progress) },
      )
      this.plan = await this.#writer.done
      this.created = this.plan.folder
      this.result = label('Created', this.list.included.length, size(this.plan.bytes), this.plan.target)
    } catch (e) {
      this.#fail(e)
      if (this.error?.code === 'Conflict') this.list = undefined
    } finally {
      this.building = this.confirming = false
      this.#writer = undefined
    }
  }
}
