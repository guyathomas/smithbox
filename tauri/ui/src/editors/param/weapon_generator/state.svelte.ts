/** What the page keeps for a project. It goes away whenever another tool or tab is shown. */
import { SvelteSet } from 'svelte/reactivity'
import { ApiError, type ProjectApi } from '$lib/api'
import type { GeneratedRows, GeneratorChange, LearnedRules } from '../../../bindings/ed-param/weapon_generator'
import { perProject } from '../finders_compare/state.svelte'

/** A change of the settings. Fails when it couldn't be done, and the page shows why. */
export type Change = (change: GeneratorChange) => Promise<void>

class Kept {
  /** The infusions that are open, and the rules whose sources and groups are shown. */
  readonly opened = new SvelteSet<number>()
  /** Goes up with the settings: every page of the project asks for them again. */
  round = $state(0)
  busy = $state(false)
  failed = $state.raw<ApiError>()
  learned = $state.raw<LearnedRules>()
  made = $state.raw<GeneratedRows>()
  #api: ProjectApi

  constructor(api: ProjectApi) {
    this.#api = api
  }

  async #run<R>(work: () => Promise<R>): Promise<R> {
    this.failed = undefined
    try {
      return await work()
    } catch (error) {
      this.failed = ApiError.from(error)
      throw error
    } finally {
      this.round++
    }
  }

  load = () => this.#run(() => this.#api.startTask('param/weapon-generator/load').done)

  change: Change = async (change) => {
    await this.#run(() => this.#api.startTask('param/weapon-generator/change', { change }).done)
  }

  async learn() {
    this.busy = true
    this.learned = undefined
    try {
      this.learned = await this.#run(() => this.#api.startTask('param/weapon-generator/learn').done)
    } finally {
      this.busy = false
    }
  }

  async generate(view: number) {
    this.busy = true
    this.made = undefined
    try {
      this.made = await this.#run(() => this.#api.call('param/weapon-generator/generate', { view }))
    } finally {
      this.busy = false
    }
  }

  toggle(id: number) {
    if (!this.opened.delete(id)) this.opened.add(id)
  }
}

export const keptOf = perProject((api) => new Kept(api))
