import { SvelteMap } from 'svelte/reactivity'
import { ApiError, type ProjectApi } from '$lib/api'
import { t } from '$lib/kit'
import { defineShortcuts, keyText, report } from '$lib/shell'
import type { CameraStatus, ClipFile, ClipInfo, ViewportId } from '../../../bindings/ed-preview/clips'

const shortcut = 'MapEditor_Camera_Record_Toggle'
const mounted = new SvelteMap<string, Recorder>()

/** Keep the take and transport with the view while the Tools panel is closed. A late poll
 * must never bring a stopped recording back. A previous panel may still be saving a clip. */
export class Recorder {
  armed = $state(false)
  private running = $state(false)
  status = $state.raw<CameraStatus>({ mode: 'Idle', name: '', seconds: 0, samples: 0 })
  busy = $derived(this.running || this.status.mode === 'Saving')
  error = $state.raw<ApiError>()
  message = $state('')
  revision = $state(0)
  active = $derived(this.status.mode === 'Recording' || this.status.mode === 'Playing')
  polling = $derived(!this.running && (this.active || this.status.mode === 'Saving'))
  hasTake = $derived(this.status.mode === 'Recording' || this.status.mode === 'Unsaved')
  key = $derived(keyText(shortcut) || t('MAP_CameraRecord_Record_Header'))
  private current = $state.raw<ClipInfo>()
  playingName = $derived(this.current?.name ?? this.status.name)
  private last: Promise<void> = Promise.resolve()
  private sequence = 0

  constructor(
    private api: ProjectApi,
    readonly viewport: ViewportId,
  ) {}

  async update() {
    const id = ++this.sequence
    try {
      const next = await this.api.call('preview/clips/status', this.viewport)
      if (id === this.sequence) {
        if (this.status.mode === 'Saving' && next.mode === 'Idle') this.revision++
        this.status = next
        if (next.mode !== 'Playing') this.current = undefined
      }
    } catch (reason) {
      if (id === this.sequence) this.error = ApiError.from(reason)
    }
  }

  private action(job: () => Promise<void>) {
    if (this.busy) return this.last
    this.running = true
    this.error = undefined
    this.message = ''
    this.sequence++
    this.last = job()
      .catch((error) => {
        this.error = ApiError.from(error)
      })
      .finally(async () => {
        await this.update()
        this.running = false
      })
    return this.last
  }

  setArmed(value: boolean) {
    if (this.busy) return
    this.armed = value
    if (!value && this.hasTake) return this.stop()
  }

  toggle() {
    if (!this.armed || this.busy) return
    if (this.hasTake) return this.stop()
    return this.action(async () => {
      await this.api.call('preview/clips/start', this.viewport)
    })
  }

  stop() {
    return this.action(async () => {
      const saved = await this.api.startTask('preview/clips/stop', this.viewport).done
      if (saved) {
        this.message = t('MAP_CameraRecord_Status_Saved', saved.name, saved.duration.toFixed(2), saved.samples)
        this.revision++
      }
    })
  }

  // Same-named clips can come from both the local folder and the C# installation.
  isPlaying(file: ClipFile) {
    return (
      this.status.mode === 'Playing' &&
      this.current?.file.key === file.key &&
      this.current.file.revision === file.revision
    )
  }

  renamed(file: ClipFile, updated: ClipInfo) {
    if (this.isPlaying(file)) this.current = updated
  }

  play(clip: ClipInfo) {
    if (this.isPlaying(clip.file)) return this.stop()
    return this.action(async () => {
      const loaded = await this.api.startTask('preview/clips/play', { viewport: this.viewport, file: clip.file }).done
      this.current = clip
      if (!loaded) this.message = t('MAP_CameraRecord_Status_Map_Not_Loaded', clip.mapId)
    })
  }

  async flush() {
    await this.last
    if (this.hasTake) {
      await this.stop()
      if (this.error) report(this.error)
    }
  }
}

function key(api: ProjectApi, id: ViewportId) {
  return JSON.stringify([api.id, id])
}

export function recorderFor(api: ProjectApi, id: ViewportId | undefined) {
  return id === undefined ? undefined : mounted.get(key(api, id))
}

/** Called by the viewport lease's disposer. Releasing in a separate Svelte cleanup could leave
 * the take unreachable if that cleanup ran first. */
export function releaseRecorder(api: ProjectApi, id: ViewportId) {
  const name = key(api, id)
  const recorder = mounted.get(name)
  mounted.delete(name)
  return recorder?.flush()
}

export function mountRecorder(api: ProjectApi, id: () => ViewportId | undefined, focused = () => true) {
  const recorder = $derived.by(() => {
    const current = id()
    if (current !== undefined) return new Recorder(api, current)
  })
  $effect(() => {
    const value = recorder
    if (!value) return
    const name = key(api, value.viewport)
    mounted.set(name, value)
    void value.update()
  })
  $effect(() => {
    const value = recorder
    if (!value?.polling) return
    let disposed = false
    let timer: ReturnType<typeof setTimeout>
    const poll = async () => {
      await value.update()
      if (!disposed) timer = setTimeout(poll, 180)
    }
    timer = setTimeout(poll, 180)
    return () => {
      disposed = true
      clearTimeout(timer)
    }
  })
  defineShortcuts([
    {
      id: shortcut,
      context: 'map',
      run: () => {
        if (!focused() || !recorder?.armed) return false
        void recorder.toggle()
        return true
      },
    },
  ])
  return {
    get current() {
      return recorder
    },
  }
}
