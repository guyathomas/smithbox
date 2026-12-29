<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { keyText, openTool } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import { affected } from './options'
  import { Session, fp, l, release } from './session.svelte'
  import { filters } from './filters'

  const api = useProject()
  const session = new Session(api)
  const scene = editorViewport<number>({
    api,
    open: () => api.startTask('lua/viewport/open').done,
    draw: (id, reload) => session.sync(id, reload),
    outdated: (event) => affected(api.id, event),
  })
  $effect(() => {
    if (scene.id === undefined && scene.error) session.offline()
  })
  const { settings, menu } = filters()
  const data = $derived(session.data)
  const walk = $derived(data?.walk)
  const playing = $derived(data?.running)
  const toggle = $derived({
    label: l(playing ? 'Simulation_Stop' : 'Simulation_Play'),
    icon: playing ? ('Stop' as const) : ('Play' as const),
    disabled: !data?.goal || session.busy,
    tip: l('Simulation_Toggle_TT'),
    onselect: session.toggle,
  })
  const reset = $derived({
    label: l('Battle_Reset_Positions'),
    icon: 'Refresh' as const,
    tip: l('Battle_Reset_Positions_TT'),
    disabled: !data?.cast.loaded && !data?.cast.target_loaded,
    onselect: () => session.perform({ kind: 'ResetPositions' }),
  })
  const frame = $derived({
    label: l('Viewport_Frame'),
    icon: 'Expand' as const,
    tip: l('Viewport_Frame_TT'),
    disabled: reset.disabled,
    onselect: () => session.perform({ kind: 'Frame' }),
  })
  const firstPerson = $derived({
    label: fp(walk ? 'Exit' : 'Enter'),
    icon: walk ? ('SignOut' as const) : ('Male' as const),
    disabled: !walk && !!session.blocked,
    tip: walk ? l('Viewport_First_Person_Exit_TT') : (session.blocked ?? fp('Enter_TT', release())),
    onselect: walk ? session.leave : session.enter,
  })
  const actions = $derived([toggle, reset, frame, firstPerson])
  function first(): MenuItem[] {
    return [
      ...actions,
      '-',
      { label: l('Tool_Battle_Simulation'), onselect: () => openTool('lua/battle') },
      { label: l('Tool_First_Person'), onselect: () => openTool('lua/first-person') },
      { label: l('Tool_Viewport_Filters'), onselect: () => openTool('lua/filters') },
      { label: t('MODEL_Editor_Viewport_Refresh'), onselect: scene.refresh },
    ]
  }
</script>

{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />{:else}<EmptyState
      title={t('VIEWPORT_Editor_Loading')}
    />{/if}
{:else}
  {#key scene.id}
    <Viewport
      viewport={scene.id}
      look={session.look}
      menus={{ first, filters: menu, settings: () => controlMenu('lua') }}
      onended={scene.reopen}
    >
      {#snippet quick()}
        {#each [toggle, reset, frame, firstPerson] as button (button.label)}
          <IconButton
            plain
            label={button.label}
            icon={button.icon}
            tip={button.tip}
            disabled={button.disabled}
            onclick={button.onselect}
          />
        {/each}
        <IconButton plain icon="Sliders" label={l('Tool_Battle_Simulation')} onclick={() => openTool('lua/battle')} />
      {/snippet}
      {#snippet lines()}
        {#if data?.cast.loaded}<p>{data.cast.actor} {data.cast.actor_alias} {data.time.current?.name ?? ''}</p>{/if}
        {#if data?.cast.step}<p>{data.cast.step.text}</p>{/if}
        {#if data?.status}<p>{data.status}</p>{/if}
        {#if session.error || scene.error}<p>{(session.error ?? scene.error)?.message}</p>{:else if data?.problem}<p>
            {data.problem}
          </p>{/if}
      {/snippet}
      {#snippet children()}
        {#if walk}
          {#if walk.captured && settings.values.LuaEditor_FirstPerson_Crosshair}<div
              class="crosshair"
              aria-hidden="true"
            ></div>{/if}
          <div class="walk" role="status">
            {#if walk.last && walk.last[1] < 1.2}<div>{walk.last[0]}</div>{/if}
            {walk.captured
              ? fp(
                  'Overlay_Walking',
                  release(),
                  keyText('LuaEditor_FirstPerson_Estus'),
                  keyText('LuaEditor_FirstPerson_Roll'),
                  keyText('MapEditor_FirstPerson_Jump'),
                  keyText('MapEditor_FirstPerson_Run'),
                )
              : fp('Overlay_Paused', release())}
          </div>
        {/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .walk,
  .crosshair {
    position: absolute;
    left: 50%;
    pointer-events: none;
  }
  .walk {
    max-width: 94%;
    width: max-content;
    bottom: 0.7rem;
    padding: 0.3rem 0.65rem;
    transform: translateX(-50%);
    text-align: center;
    color: white;
    background: rgb(0 0 0 / 70%);
    border-radius: 0.25rem;
  }
  .crosshair {
    top: 50%;
    filter: drop-shadow(0 1px 1px black);
  }
  .crosshair::before,
  .crosshair::after {
    content: '';
    background: white;
    width: 15px;
    height: 2px;
    position: absolute;
    transform: translate(-50%, -50%);
  }
  .crosshair::after {
    transform: translate(-50%, -50%) rotate(90deg);
  }
</style>
