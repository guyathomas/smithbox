import type { ProjectApi } from '$lib/api'
import type { MovieFrames } from '../../../bindings/ed-texture/movies'
import { toScene, type Camera, type Scene, type SceneNode } from './scene'

/** How a view shows its movie. Nothing of it is saved. */
export class MovieLook {
  /** What the rest belongs to. */
  doc = $state<number>()
  frames = $state.raw<MovieFrames>({ root: 0, sprites: {} })
  /** The keys of the instances that the user doesn't want to see. */
  hidden = $state.raw<ReadonlySet<string>>(new Set())
  /** Those whose contents the list shows. */
  open = $state.raw<ReadonlySet<string>>(new Set())
  selected = $state<string>()
  /** An instance that the list scrolls to. The list takes it away. */
  reveal = $state<string>()
  /** Under the pointer in the list. */
  hovered = $state<string>()
  /** Undefined shows the whole stage. */
  camera = $state.raw<Camera>()
  showBounds = $state(true)
  showText = $state(true)
  /** A move is for all keyframes of an animation. */
  wholeTrack = $state(true)
  allowRename = $state(false)

  #scene: { key: string; scene: Promise<Scene> } | undefined

  /** Another movie starts from the beginning. */
  show(doc: number) {
    if (this.doc === doc) return
    this.doc = doc
    this.frames = { root: 0, sprites: {} }
    this.hidden = new Set()
    this.open = new Set()
    this.selected = this.reveal = this.hovered = undefined
    this.camera = undefined
  }

  select(node: SceneNode | undefined, reveal = false) {
    this.selected = node?.key
    if (!reveal || !node) return
    this.reveal = node.key
    const open = new Set(this.open)
    for (let outer = node.parent; outer; outer = outer.parent) open.add(outer.key)
    this.open = open
  }

  setHidden(keys: Iterable<string>, isHidden: boolean) {
    const hidden = new Set(this.hidden)
    for (const key of keys) {
      if (isHidden) hidden.add(key)
      else hidden.delete(key)
    }
    this.hidden = hidden
  }

  setSprite(id: number, frame: number) {
    this.frames = { ...this.frames, sprites: { ...this.frames.sprites, [id]: frame } }
  }

  /** The scene, which the panels of the view ask for once together. */
  sceneOf(api: ProjectApi, movie: number, frames: MovieFrames): Promise<Scene> {
    const key = `${movie} ${JSON.stringify(frames)}`
    if (this.#scene?.key !== key) {
      const scene = api.call('texture/movie/scene', { movie, frames }).then(toScene)
      const asked = (this.#scene = { key, scene })
      scene.catch(() => this.#scene === asked && this.outdated())
    }
    return this.#scene!.scene
  }

  outdated() {
    this.#scene = undefined
  }
}
