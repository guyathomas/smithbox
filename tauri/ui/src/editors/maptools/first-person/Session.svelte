<script lang="ts">
  import { onMount } from 'svelte'
  import { onAnyEvent, useProject } from '$lib/api'
  import { Button, ErrorPanel, NumberField, Section, t } from '$lib/kit'
  import { keyText, settingsOf } from '$lib/shell'
  import { boundTo } from '$lib/shell/shortcuts.svelte'
  import type { Status } from '../../../bindings/ed-maptools/collision-world'
  import type { Action, Info } from '../../../bindings/ed-maptools/first-person'
  import { isOf, run } from '../../map/ui/shared.svelte'
  import { l, releaseKey, type WalkView } from './state.svelte'
  import Options from './Options.svelte'

  const { view, walker }: { view: number; walker: WalkView } = $props()
  const api = useProject()
  const keys = ['Run', 'Jump', 'Noclip', 'Teleport', 'Release'] as const
  const settings = settingsOf(['MapEditor_ModelLoad_Collisions', 'MapEditor_FirstPerson_Show_Controls'])
  const disabled = $derived(settings.values.MapEditor_ModelLoad_Collisions === false)
  const controls = $derived(settings.values.MapEditor_FirstPerson_Show_Controls ?? true)
  const info = $derived(walker.current)
  const walking = $derived(info?.walking)
  let collision = $state.raw<Status>()
  let problem = $state.raw<unknown>()
  let loading = $state(false)
  let working = $state(false)
  let alive = false
  let generation = 0
  let cancel: (() => Promise<void>) | undefined
  let nextBuild = 0
  let pending = false
  let refreshing = false
  const busy = $derived(working || loading || !!collision?.building)
  const enterBlock = $derived(
    !info?.point
      ? 'No_Spawn'
      : busy
        ? 'Wait_Build'
        : !info.ready
          ? 'No_Collision'
          : info.validity !== 'Ready'
            ? 'Spawn_Not_Ready'
            : !info.viewport
              ? 'No_Viewport'
              : undefined,
  )
  const status = () => api.call('map/collision-world/status', { view })

  function show(result: Info, request: number) {
    if (!alive || generation !== request) return
    // A lost viewport focus can precede the browser's pointerlockchange.
    if (walker.current?.walking?.captured && result.walking && !result.walking.captured && walker.look.captured)
      walker.look.pause()
    walker.current = result
    if (!result.walking && walker.look.active) walker.look.end()
  }
  function fail(error: unknown) {
    if (!alive) return
    walker.look.pause()
    problem = error
  }
  async function send(action: Action) {
    const request = ++generation
    const result = await api.call('map/first-person/action', { view, action })
    show(result, request)
    return result
  }
  async function build(force: boolean) {
    if (loading) return
    loading = true
    const task = api.startTask('map/collision-world/build', { view, force })
    cancel = () => task.cancel()
    try {
      collision = await task.done
      if (alive) await send({ kind: 'Refresh' })
    } finally {
      loading = false
      cancel = undefined
      pending = true
    }
  }
  async function perform(action: Action, prepare = false) {
    if (working) return
    working = true
    problem = undefined
    try {
      if (prepare && (!info?.ready || collision?.out_of_date)) await build(false)
      if (alive) await send(action)
    } catch (error) {
      fail(error)
    } finally {
      working = false
    }
  }
  async function poll() {
    if (!alive || refreshing) return
    refreshing = true
    try {
      const request = generation
      const state = await status()
      if (!alive) return
      collision = state
      if (loading || working || request !== generation) return
      if (walking && (!info?.viewport || disabled || state.failed)) {
        leave()
      } else if (walking && state.out_of_date && !state.building && Date.now() >= nextBuild) {
        nextBuild = Date.now() + 2000
        await build(false)
      } else if (pending) {
        pending = false
        await send({ kind: 'Refresh' })
      } else {
        show(await api.call('map/first-person/status', view), request)
      }
    } catch (error) {
      fail(error)
    } finally {
      refreshing = false
    }
  }
  function leave() {
    walker.look.end()
    if (alive) void send({ kind: 'Exit' }).catch(fail)
  }
  async function enter() {
    if (busy || enterBlock) return
    working = true
    problem = undefined
    try {
      const entered = send({ kind: 'Enter' })
      // Request the pointer from the button's click. The asynchronous command may
      // finish after the browser's transient user activation has expired.
      walker.look.begin({
        changed: (active) => {
          void entered
            .then(async ({ serial }) => {
              if (alive && active === walker.look.captured) await send({ kind: 'Capture', serial, active })
            })
            .catch(fail)
        },
        exit: leave,
        releaseKey: (event) => boundTo('MapEditor_FirstPerson_Release', event),
        refused: () => (problem = t('MAP_Walk_Mouse_Denied')),
      })
      await entered
    } catch (error) {
      walker.look.end()
      fail(error)
    } finally {
      working = false
    }
  }
  function point(text: string, target: { axis: number; point: number[] }) {
    const n = Number(text)
    if (!text.trim() || !Number.isFinite(n)) throw new Error(t('MAP_Walk_Invalid_Point'))
    const [x, y, z] = target.point
    const p: [number, number, number] = [x!, y!, z!]
    p[target.axis] = n
    return perform({ kind: 'Place', point: p }, true)
  }

  onMount(() => {
    alive = true
    void perform({ kind: 'Show' }).then(poll)
    const remove = onAnyEvent((event) => {
      if (
        isOf(event, api.id, view) ||
        (event.kind === 'doc-changed' && event.project === api.id) ||
        (event.kind === 'settings-changed' &&
          (!event.keys.length ||
            event.keys.some((k) => k.startsWith('MapEditor_FirstPerson_') || k === 'MapEditor_ModelLoad_Collisions')))
      ) {
        pending = true
      }
    })
    let tick = 0
    const timer = setInterval(() => {
      if (pending || loading || collision?.building || walking || info?.picking || ++tick >= 12) {
        tick = 0
        void poll()
      }
    }, 160)
    return () => {
      alive = false
      remove()
      clearInterval(timer)
      if (cancel) run(cancel())
      walker.look.end()
      walker.current = undefined
      void api.call('map/first-person/action', { view, action: { kind: 'Hide' } }).catch(() => {})
    }
  })
</script>

{#if problem}<ErrorPanel error={problem} compact />{/if}
{#if disabled}<p>{l('Collision_Loading_Off')}</p>{/if}
<Section title={l('Spawn_Header')} tip={l('Spawn_Header_TT')}>
  {#if info?.point}
    <p>{l('Spawn_State_' + (info.validity ?? 'None'))}</p>
    <div class="point">
      {#each info.point as v, axis (axis)}
        <NumberField
          label={'XYZ'[axis]!}
          value={String(Number(v.toFixed(4)))}
          disabled={!!walking || busy}
          target={{ axis, point: info.point }}
          oncommit={point}
        />
      {/each}
    </div>
  {:else}
    <p>{l('Spawn_None')}</p>
  {/if}
  <div class="buttons">
    <Button
      disabled={info?.picking ? working : disabled || !!walking || busy || !info?.viewport}
      onclick={() => (info?.picking ? perform({ kind: 'Exit' }) : perform({ kind: 'Pick' }, true))}
    >
      {l(info?.picking ? 'Pick_Cancel' : 'Pick')}
    </Button>
    <Button
      disabled={disabled || !!walking || busy || !info?.viewport}
      onclick={() => perform({ kind: 'FromCamera' }, true)}
    >
      {l('From_Camera')}
    </Button>
    <Button
      disabled={disabled || !!walking || busy || !info?.selection}
      onclick={() => perform({ kind: 'FromSelection' }, true)}
    >
      {l('From_Selection')}
    </Button>
    <Button disabled={!!walking || busy || !info?.point} onclick={() => perform({ kind: 'Clear' })}>
      {l('Clear_Spawn')}
    </Button>
  </div>
  {#if info?.picking}<p>{l(loading || collision?.building ? 'Status_Picking_Wait' : 'Status_Picking')}</p>{/if}
  {#if info?.message}<p role="status">{l('Status_' + info.message)}</p>{/if}
</Section>
<Section title={l('Walk_Header')} tip={l('Walk_Header_TT')}>
  {#if walking}
    <p>{l(walking.captured ? 'State_Walking' : 'State_Paused', releaseKey())}</p>
    <code>{walking.feet.map((v) => v.toFixed(2)).join(' · ')}</code>
    <Button onclick={leave}>{l('Exit')}</Button>
  {:else}
    <Button disabled={disabled || !!enterBlock} onclick={enter}>{l('Enter')}</Button>
    {#if enterBlock && info?.point}<p>{l('Enter_' + enterBlock)}</p>{/if}
  {/if}
</Section>
<Section
  title={l('Controls_Header')}
  bind:open={() => controls, (v) => settings.set({ MapEditor_FirstPerson_Show_Controls: v })}
>
  {#if controls}
    <div>
      {l('Control_Move', keyText('MoveForward'), keyText('MoveLeft'), keyText('MoveBackward'), keyText('MoveRight'))}
    </div>
    <div>{l('Control_Look')}</div>
    {#each keys as name (name)}
      <div>
        {l(
          'Control_' + name,
          keyText(('MapEditor_FirstPerson_' + name) as `MapEditor_FirstPerson_${typeof name}`) ?? '—',
        )}
      </div>
    {/each}
  {/if}
</Section>
<Section title={l('Collision_Header')} tip={l('Collision_Header_TT')}>
  {#if collision}
    {#if collision.building || loading}
      <p role="status">{l('Building', collision.done, collision.total)}</p>
    {:else if collision.failed}<p role="alert">{l('Build_Failed')}</p>
    {:else if collision.maps}
      <div>{l('Built_Map', collision.maps, collision.map_parts, collision.map_triangles)}</div>
      {#if collision.map_parts_filtered}<div>
          {l('Built_Map_Filtered', collision.map_parts_filtered, info?.hit_filter)}
        </div>{/if}
      {#if collision.map_parts_fallback || collision.map_parts_missing}<div>
          {l('Built_Map_Other', collision.map_parts_fallback, collision.map_parts_missing)}
        </div>{/if}
      <div>{l('Built_Assets', collision.asset_placements, collision.asset_models, collision.asset_triangles)}</div>
      <div>
        {l('Built_Cost', (collision.memory_bytes / 1048576).toFixed(1), (collision.milliseconds / 1000).toFixed(2))}
      </div>
      {#if collision.out_of_date}<p>{l('Out_Of_Date')}</p>{/if}
    {:else}<p>{l('Not_Built')}</p>{/if}
    {#if collision.errors.length}
      <details>
        <summary>{l('Built_Errors', collision.errors.length)}</summary>
        {#each collision.errors as error, i (i)}<p>{error}</p>{/each}
      </details>
    {/if}
  {/if}
  <Button
    disabled={disabled || busy}
    onclick={() => {
      problem = undefined
      void build(true).catch(fail)
    }}
  >
    {l('Build')}
  </Button>
</Section>

<Options />

<style>
  .point {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin-top: 0.35rem;
  }
  p {
    margin: 0.3rem 0;
  }
  code {
    margin-right: 0.5rem;
  }
  details {
    overflow-wrap: anywhere;
  }
</style>
