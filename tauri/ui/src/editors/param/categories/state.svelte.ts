import { ApiError, type ProjectApi } from '$lib/api'
import type {
  ParamCategoryAction,
  ParamCategoryItem,
  ParamCategoryList,
  ParamCategoryPosition,
} from '../../../bindings/ed-param/categories'
import { perProject } from '../finders_compare/state.svelte'

interface Draft {
  key: string | null
  name: string
  params: string[]
  position: ParamCategoryPosition
}

/** Keep a draft when the user switches tools. Never refresh its revision behind it. */
class Categories {
  panel = $state.raw<ParamCategoryList>()
  draft = $state<Draft>()
  selected = $state('')
  busy = $state(false)
  error = $state.raw<ApiError>()
  #api: ProjectApi

  constructor(api: ProjectApi) {
    this.#api = api
  }

  edit(entry?: ParamCategoryItem) {
    this.error = undefined
    this.draft = entry
      ? { key: entry.key, name: entry.name || entry.key, params: [...entry.params], position: entry.position }
      : { key: null, name: '', params: [], position: 'Normal' }
  }

  load = () => (this.draft ? Promise.resolve() : this.run())
  save = () => {
    if (this.draft) return this.run({ kind: 'Save', ...this.draft, params: [...this.draft.params] })
  }

  async run(action?: ParamCategoryAction, revision = this.panel?.revision) {
    if (this.busy || (action && revision === undefined)) return
    this.busy = true
    this.error = undefined
    try {
      const panel =
        action && revision !== undefined
          ? await this.#api.startTask('param/categories/change', { revision, action }).done
          : await this.#api.startTask('param/categories/load').done
      const wanted = action?.kind === 'Save' ? (action.key ?? action.name.trim()) : this.selected
      this.panel = panel
      this.selected = panel.items.some((item) => item.key === wanted) ? wanted : (panel.items[0]?.key ?? '')
      this.draft = undefined
    } catch (error) {
      this.error = ApiError.from(error)
    } finally {
      this.busy = false
    }
  }
}

export const categories = perProject((api) => new Categories(api))
