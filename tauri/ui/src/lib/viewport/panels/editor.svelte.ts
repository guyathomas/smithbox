import { ApiError, onAnyEvent, onMissedEvents, type Event, type ProjectApi } from '$lib/api'
import { liveSettings, type LiveSettings } from '$lib/settings'
import type { ViewportId } from '../../../bindings/sb-render/presenter'
import type { PictureInfo } from '../canvas'
import { useViewport } from './active.svelte'

interface Editor<T> {
  api: ProjectApi
  settings?: LiveSettings
  /** The map and model editors consume Material Editor preview updates. */
  materials?: boolean
  /** Reads the view now. Called once for every view the panel is assigned to. */
  open: () => Promise<ViewportId>
  draw: (viewport: ViewportId, reload: boolean) => Promise<T>
  /** In a view with several canvases only the focused one owns its tools. */
  active?: () => boolean
  /** Commit transient work owned by this view before its lease is released. */
  beforeRelease?: (viewport: ViewportId) => Promise<void> | undefined
  outdated: (event: Event, last: T | undefined) => boolean | 'reload'
}

/** A mounted panel owns a viewport. There can be just one rebuild at a time. Changes that arrive during
 * a load are combined into a single follow-up, and late answers of an old panel cannot replace the new one. */
export function editorViewport<T>({
  api,
  settings = liveSettings(),
  materials = false,
  open,
  draw,
  outdated,
  beforeRelease,
  active,
}: Editor<T>) {
  // Wait for the saved switch before opening a GPU device. A settings refresh
  // that leaves it unchanged must not replace the viewport or move its camera.
  const enabled = $derived(settings.value ? settings.value.Viewport_Enable_Rendering !== false : !!settings.error)
  let id = $state<ViewportId>()
  useViewport().bind(() => (active && !active() ? undefined : id))
  let picture = $state.raw<T>()
  let error = $state.raw<ApiError>()
  let attempt = $state(0)
  let refresh = (_reload: boolean) => {}

  $effect(() => {
    void attempt
    let disposed = false
    let viewport: ViewportId | undefined
    let loading = false
    let pending = false
    let reload = false
    id = undefined
    error = undefined
    picture = undefined
    if (!enabled) return

    const release = (value: ViewportId) =>
      void api.call('viewport/release', value).catch(() => {
        // A closed project has already disposed its viewports.
      })
    async function update() {
      if (loading || disposed || viewport === undefined) return
      loading = true
      try {
        while (pending && !disposed) {
          pending = false
          const full = reload
          reload = false
          try {
            const next = await draw(viewport, full)
            if (!disposed) {
              picture = next
              error = undefined
            }
          } catch (reason) {
            if (!disposed) error = ApiError.from(reason)
          }
        }
      } finally {
        loading = false
      }
    }
    refresh = (full) => {
      pending = true
      reload ||= full
      void update()
    }
    let preview: ReturnType<typeof setTimeout> | undefined
    function previewWhenIdle() {
      if (disposed || settings.value?.MaterialEditor_Live_Preview === false) return
      if (document.querySelector(':active')) preview = setTimeout(previewWhenIdle, 50)
      else refresh(false)
    }
    const stop = onAnyEvent((event) => {
      if (materials) {
        const changed = event.kind === 'materials-changed' && event.project === api.id
        if (changed && event.saved) {
          refresh(false)
          return
        }
        if (changed || (event.kind === 'settings-changed' && event.keys.includes('MaterialEditor_Live_Preview'))) {
          clearTimeout(preview)
          preview = setTimeout(previewWhenIdle, 350)
        }
      }
      // A replacement may already be reading a different document.
      const change = outdated(event, loading ? undefined : picture)
      if (change) refresh(change === 'reload')
    })
    const resume = onMissedEvents(() => refresh(true))
    void open().then(
      (value) => {
        if (disposed) return release(value)
        id = viewport = value
        refresh(false)
      },
      (reason) => {
        if (!disposed) error = ApiError.from(reason)
      },
    )
    return () => {
      disposed = true
      clearTimeout(preview)
      stop()
      resume()
      if (viewport !== undefined) {
        const value = viewport
        const pending = beforeRelease?.(value)
        if (pending)
          void pending.then(
            () => release(value),
            () => release(value),
          )
        else release(value)
      }
    }
  })

  return {
    settings,
    get id() {
      return id
    },
    get picture() {
      return picture
    },
    get error() {
      return error
    },
    refresh: () => refresh(true),
    reopen: () => {
      attempt++
    },
  }
}

/** Project a world-space label with the exact view and projection matrices of the displayed picture. */
export function labelPosition(picture: PictureInfo, position: readonly number[]) {
  function multiply(matrix: Float32Array, point: readonly number[]) {
    return [0, 1, 2, 3].map(
      (i) =>
        matrix[i]! * point[0]! +
        matrix[i + 4]! * point[1]! +
        matrix[i + 8]! * point[2]! +
        matrix[i + 12]! * (point[3] ?? 1),
    )
  }
  const clip = multiply(picture.projection, multiply(picture.view, position))
  const w = clip[3]!
  if (!(w > 0 && clip[2]! >= 0 && clip[2]! <= w)) return
  const x = clip[0]! / w
  const y = clip[1]! / w
  if (Math.abs(x) <= 1 && Math.abs(y) <= 1) return { x: (x + 1) * 50, y: (1 - y) * 50 }
}

export interface Label {
  text: string
  position: number[]
  selected: boolean
  /** Absent for map overlays. Bone names can be numbers, so the text cannot identify the kind. */
  dummy?: boolean
}

/** Reserve a few screen rows around each marker, giving selected labels the first choice.
 * Dense clusters can contain hundreds of bones at a single point. Keep unselected names near
 * their markers and omit those with no free row until the camera or selection changes. */
export function placeLabels(picture: PictureInfo, labels: Label[], width: number, height: number, line: number) {
  const points: { x: number; y: number; label: Label }[] = []
  if (line < 1 || width < 1 || height < 1) return points
  const used = new Set<number>()
  const columns = Math.ceil(width / line) + 1
  const rows = Math.floor(height / line)
  for (const label of [...labels].sort((a, b) => Number(b.selected) - Number(a.selected))) {
    const position = labelPosition(picture, label.position)
    if (!position) continue
    const half = Math.min(width / 2, (label.text.length * 0.3 + 0.6) * line)
    const x = Math.max(half, Math.min(width - half, (width * position.x) / 100))
    const left = Math.floor((x - half) / line)
    const right = Math.floor((x + half) / line)
    const original = Math.floor((height * position.y) / 100 / line)
    const room = (row: number) => {
      for (let col = left; col <= right; col++) {
        if (used.has(row * columns + col)) return false
      }
      return true
    }
    for (const offset of [-1, -2, 0, -3, 1, -4, 2]) {
      const row = original + offset
      if (row < 0 || row >= rows || !room(row)) continue
      for (let col = left; col <= right; col++) used.add(row * columns + col)
      points.push({ x, y: row * line, label })
      break
    }
  }
  return points
}
