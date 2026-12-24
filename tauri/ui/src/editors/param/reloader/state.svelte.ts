/** What the pages, the menu and the shortcuts share for a project. */
import { ApiError, type ProjectApi } from '$lib/api'
import { finishEdits } from '$lib/kit'
import type { ItemsToGive, ReloadedParams } from '../../../bindings/ed-param/reloader'
import { perProject } from '../finders_compare/state.svelte'

class Kept {
  /** Whether the game has a reloader, and why it can't be used on this system. Undefined until the program said it. */
  supported = $state<boolean>()
  unavailable = $state<string>()
  busy = $state(false)
  /** How the last one ended. */
  failed = $state.raw<ApiError>()
  reloaded = $state.raw<ReloadedParams>()
  #api: ProjectApi
  #known: Promise<unknown>

  constructor(api: ProjectApi) {
    this.#api = api
    this.#known = api.call('param/reloader/panel', { view: 0 }).then(
      ({ isSupported, unavailable }) => {
        this.supported = isSupported
        this.unavailable = unavailable ?? undefined
      },
      () => {},
    )
  }

  async reload(view: number, all: boolean) {
    if (this.busy) return
    // What is typed right now belongs to it
    finishEdits()
    this.busy = true
    this.failed = undefined
    this.reloaded = undefined
    try {
      await this.#known
      if (this.supported === false) return
      this.reloaded = await this.#api.startTask('param/reloader/reload', { view, all }).done
    } catch (error) {
      this.failed = ApiError.from(error)
      throw error
    } finally {
      this.busy = false
    }
  }

  /** Whether something is being given, how that ended, and to which page it belongs. */
  giving = $state(false)
  gave = $state.raw<{ page: 'items' | 'spEffects'; text?: string; error?: ApiError }>()

  async #give(page: 'items' | 'spEffects', work: () => Promise<string>) {
    this.giving = true
    this.gave = undefined
    try {
      this.gave = { page, text: await work() }
    } catch (error) {
      this.gave = { page, error: ApiError.from(error) }
    } finally {
      this.giving = false
    }
  }

  giveItems = (items: ItemsToGive, text: (count: number) => string) =>
    this.#give('items', async () => text(await this.#api.startTask('param/give/items', items).done))

  giveSpEffect = (view: number) =>
    this.#give('spEffects', () => this.#api.startTask('param/give/sp-effect', { view }).done)
}

export const keptOf = perProject((api) => new Kept(api))
