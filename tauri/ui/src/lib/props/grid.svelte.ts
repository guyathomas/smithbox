/** What the cells of a grid need from it. */
import type { Choice, ProjectApi, PropertyEdit } from '$lib/api'
import { ApiError } from '$lib/api'
import type { Place } from './parts'

export type Texts = (string | null)[]

export class GridEdits {
  /** Why something was refused, by path. The fields show by themselves why a typed text was. */
  problems = $state<Record<string, string>>({})
  /** The target on screen as text. The problems are those of its rows. */
  shown?: string
  /** The lists that `Options::Named` means, as far as they were asked for. */
  #named = $state.raw<Record<string, Choice[]>>({})
  readonly #asked = new Set<string>()

  constructor(
    readonly api: ProjectApi,
    readonly onnavigate: () => ((command: string) => void) | undefined,
  ) {}

  /** The `props/live` calls on their way. The host runs calls side by side, and a late one would show its value after the end. */
  #running?: Promise<unknown>

  async #send(command: 'props/edit' | 'props/live', place: Place, edit: PropertyEdit) {
    if (command === 'props/edit' && this.#running) await this.#running
    const call = this.api.call(command, { target: place.target, history: place.history, edit })
    if (command === 'props/live') {
      const running = Promise.allSettled([this.#running, call]).then(() => {
        if (this.#running === running) this.#running = undefined
      })
      this.#running = running
    }
    return call
  }

  edit = async (text: Texts, place: Place) => {
    await this.#send('props/edit', place, { kind: 'Set', path: place.path, text })
    if (this.#isShown(place)) delete this.problems[place.path]
  }
  live = (text: Texts, place: Place) => this.#send('props/live', place, { kind: 'Set', path: place.path, text })
  cancel = async (place: Place) => {
    if (this.#running) await this.#running
    return this.api.call('live/cancel', place.history)
  }
  change = (edit: PropertyEdit, place: Place) => this.#send('props/edit', place, edit)

  /** A drag of a number field. */
  step = async (steps: number, place: Place, part: number, phase: 'live' | 'done' | 'cancel') => {
    const edit: PropertyEdit = { kind: 'Step', path: place.path, part, steps }
    await this.attempt(place, () => {
      if (phase === 'cancel') return this.cancel(place)
      return this.#send(phase === 'live' ? 'props/live' : 'props/edit', place, edit)
    })
  }

  #isShown = ({ target }: Pick<Place, 'path'> & Partial<Place>) =>
    !target || this.shown === undefined || this.shown === JSON.stringify(target)

  /** Shows a failure at the row. False when there was one. */
  attempt = async (place: Pick<Place, 'path'> & Partial<Place>, run: () => Promise<unknown>): Promise<boolean> => {
    try {
      await run()
      if (this.#isShown(place)) delete this.problems[place.path]
      return true
    } catch (error) {
      // The rows are those of something else by now, so the failure goes to the window's unhandledrejection
      if (!this.#isShown(place)) throw error
      this.problems[place.path] = ApiError.from(error).message
      return false
    }
  }

  named(source: string, name: string): Choice[] | undefined {
    return this.#named[`${source}\n${name}`]
  }

  /** Asks again: a list opens, and its options may be others by now. */
  fetch = async (source: string, name: string): Promise<Choice[]> => {
    const key = `${source}\n${name}`
    this.#asked.add(key)
    const choices = await this.api.call('props/options', { source, name })
    this.#named = { ...this.#named, [key]: choices }
    return choices
  }

  /** For the labels of the values on screen. Without them a value is its own label. */
  want(source: string, name: string) {
    if (this.#asked.has(`${source}\n${name}`)) return
    this.fetch(source, name).catch(() => this.#asked.delete(`${source}\n${name}`))
  }

  #renewing = false
  #again = false
  /** The options may have other names now. One round at a time, however often this comes. */
  async renew() {
    this.#again = true
    if (this.#renewing) return
    this.#renewing = true
    while (this.#again) {
      this.#again = false
      const lists = [...this.#asked].map((key) => key.split('\n') as [string, string])
      await Promise.allSettled(lists.map(([source, name]) => this.fetch(source, name)))
    }
    this.#renewing = false
  }
}
