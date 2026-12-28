import { SvelteMap } from 'svelte/reactivity'
import { onMount } from 'svelte'
import { ApiError, type ProjectApi, type ProjectId } from '$lib/api'
import { t } from '$lib/kit'
import { keyText, report } from '$lib/shell'
import { boundTo } from '$lib/shell/shortcuts.svelte'
import { MouseLook } from '$lib/viewport/canvas/mouse-look'
import type { LuaBattleAction, LuaBattleState } from '../../../bindings/ed-lua/battle'
import type { ViewportId } from '../../../bindings/sb-render/presenter'

const mounted = new SvelteMap<ProjectId, Session>()
export const sessionFor = (id: ProjectId) => mounted.get(id)
export const l = (name: string, ...args: unknown[]) => t('LUA_' + name, ...args)
export const release = () => keyText('MapEditor_FirstPerson_Release') ?? 'Esc'
export const fp = (name: string, ...args: unknown[]) => l('FirstPerson_' + name, ...args)

/** The viewport owns the session. Tools can mount, close and reopen without
 * interrupting the simulation, losing the pointer, or starting a second poll. */
export class Session {
  data = $state.raw<LuaBattleState>()
  error = $state.raw<ApiError>()
  id = $state<ViewportId>()
  busy = $state(false)
  readonly look = new MouseLook()
  private revision = 0
  private alive = true
  private polling = false
  private loading = 0
  private lastRead = 0
  private queue = Promise.resolve()
  constructor(readonly api: ProjectApi) {
    onMount(() => {
      mounted.set(api.id, this)
      const timer = setInterval(() => {
        const d = this.data
        const active = d && (d.running || d.walk || d.cast.loaded || d.cast.target_loaded || d.changes_in !== null)
        if (
          this.busy ||
          this.loading ||
          this.polling ||
          !d ||
          document.hidden ||
          (!active && Date.now() - this.lastRead < 1800)
        )
          return
        this.polling = true
        void this.read()
          .catch(this.fail)
          .finally(() => (this.polling = false))
      }, 200)
      return () => {
        this.alive = false
        clearInterval(timer)
        this.look.end()
        if (mounted.get(api.id) === this) mounted.delete(api.id)
      }
    })
  }
  private fail = (error: unknown) => {
    if (this.alive) this.error = ApiError.from(error)
  }
  private async read() {
    if (!this.alive) return
    const revision = ++this.revision
    const data = await this.api.call('lua/battle/state')
    if (!this.alive || revision !== this.revision) return
    this.data = data
    this.error = undefined
    this.lastRead = Date.now()
    if (this.look.active && !data.walk && !this.busy) this.look.end()
    if (data.stale && !this.loading && !this.busy) await this.sync(this.id, false)
  }
  async sync(viewport: ViewportId | undefined, reload: boolean) {
    if (!this.alive) return 0
    this.id = viewport
    ++this.revision
    this.loading++
    try {
      const stamp = await this.api.startTask('lua/battle/sync', { viewport: viewport ?? null, reload }).done
      if (this.id === viewport) await this.read()
      return stamp
    } catch (error) {
      if (this.id === viewport) {
        await this.read().catch(this.fail)
        this.fail(error)
      }
      throw error
    } finally {
      this.loading--
    }
  }
  // A failed graphics initialization still permits evaluating and editing inputs.
  offline() {
    void this.sync(undefined, false).catch(this.fail)
  }
  private send(action: LuaBattleAction) {
    const viewport = this.id
    const stamp = this.data?.stamp
    const run = async () => {
      if (!this.alive || viewport !== this.id || stamp === undefined) return
      this.busy = true
      ++this.revision
      try {
        await this.api.call('lua/battle/do', { stamp, viewport: viewport ?? null, action })
        if (!this.alive || this.id !== viewport) return
        if (['Character', 'Npc', 'Target', 'Think', 'Table', 'ResetInputs'].includes(action.kind)) {
          await this.sync(viewport, false)
        } else await this.read()
      } finally {
        this.busy = false
      }
    }
    const next = this.queue.then(run)
    this.queue = next.catch(() => {})
    return next
  }
  perform = (action: LuaBattleAction) => {
    void this.send(action).catch((error) => {
      this.fail(error)
      if (this.alive) report(error)
    })
  }
  show = (line: number) => {
    if (line > 0) this.perform({ kind: 'Show', line })
  }
  toggle = () => this.perform({ kind: 'Run', playing: !this.data?.running })
  retry = () => void this.sync(this.id, true).catch(this.fail)
  get blocked(): string | undefined {
    if (this.id === undefined) return fp('No_Viewport')
    if (!this.data?.cast.loaded) return fp('No_Character')
  }
  leave = () => {
    this.look.end()
    if (this.alive) this.perform({ kind: 'Walk', active: false })
  }
  enter = () => {
    if (this.blocked || this.busy) return
    const entered = this.send({ kind: 'Walk', active: true })
    // A browser only grants pointer lock while the initiating click is active.
    this.look.begin({
      changed: (active) => {
        void entered
          .then(() => {
            if (this.alive && active === this.look.captured) this.perform({ kind: 'Capture', active })
          })
          .catch(this.fail)
      },
      releaseKey: (event) => boundTo('MapEditor_FirstPerson_Release', event),
      exit: this.leave,
      refused: () => report(new Error(t('MAP_Walk_Mouse_Denied'))),
    })
    void entered.catch((error) => {
      this.look.end()
      this.fail(error)
    })
  }
}
