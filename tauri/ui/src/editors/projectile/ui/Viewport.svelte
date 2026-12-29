<script lang="ts">
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { defineShortcuts, keyText, openTool } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { ProjectilePicture } from '../../../bindings/ed-projectile/viewport'
  import { disabled, effectFilters, overlays, playFlags, pref, reroll, type Flag } from './controls'
  import { mount } from './player.svelte'
  import { l, run, useSimulation } from './shared.svelte'

  const sim = useSimulation()
  const { api } = sim
  const settings = liveSettings()
  const pause = () => api.call('projectile/play', { kind: 'Pause' }).then(() => {})
  const scene = editorViewport<ProjectilePicture>({
    api,
    open: () => api.startTask('projectile/viewport/open', null).done,
    draw: (viewport, reload) => api.startTask('projectile/viewport/sync', { viewport, reload }).done,
    beforeRelease: pause,
    outdated: (event) => {
      if (event.kind === 'settings-changed') {
        if (!event.keys.length || event.keys.some((k) => k.startsWith('GFX_') || k === 'Viewport_Enable_Texturing'))
          return 'reload'
        return event.keys.some(
          (k) =>
            k.startsWith('ProjectileEditor_') ||
            k.startsWith('FxEditor_') ||
            k.startsWith('Viewport_Environment_') ||
            k.startsWith('Viewport_GI_') ||
            k.startsWith('Viewport_Map_') ||
            k === 'Viewport_Render_Mode',
        )
      }
      if (event.kind === 'view-changed')
        return (
          event.project === api.id &&
          ((event.editor === 'projectile' && event.change === 'Active') ||
            event.editor === 'param' ||
            event.editor === 'fx')
        )
      return (
        ((event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === api.id) ||
        event.kind === 'locale-changed'
      )
    },
  })
  const current = mount(
    api,
    () => scene.id,
    () => scene.picture,
  )
  const player = $derived(current.active)
  const status = $derived(player?.status)
  const active = $derived(Boolean(sim.shown?.simulated))
  const playing = $derived(status?.simulation === sim.shown?.simulation ? status?.playing : sim.shown?.playing)
  const damage = $derived(status?.damage)
  const playLabel = $derived(l(playing ? 'Pause' : 'Play'))
  const shortcut = 'ProjectileEditor_Toggle_Playback'
  function toggle() {
    if (active && player) run(player.control({ kind: 'Toggle' }))
  }
  function stop() {
    if (player) run(player.control({ kind: 'Stop' }))
  }
  function frame() {
    if (player) run(player.frame())
  }
  function shuffle() {
    run(settings.change({ ProjectileEditor_Seed: reroll(settings.value?.ProjectileEditor_Seed) }))
  }
  defineShortcuts([{ id: shortcut, context: 'projectile', run: () => (active ? toggle() : false) }])
  function flag(name: Flag): MenuItem {
    const key = pref(name)
    return {
      label: l(name),
      tip: l(name + '_TT'),
      checked: settings.value?.[key] ?? false,
      disabled: disabled(name, settings.value ?? {}),
      onselect: () => run(settings.change({ [key]: !settings.value?.[key] })),
    }
  }
  const first = (): MenuItem[] => [
    { label: l('Tool_Playback'), onselect: () => openTool('projectile/playback') },
    {
      label: playLabel,
      tip: l('Play_Pause_TT', keyText(shortcut)),
      shortcut: keyText(shortcut),
      disabled: !active,
      onselect: toggle,
    },
    { label: l('Stop'), disabled: !active, onselect: stop },
    { label: l('Frame_Simulation'), tip: l('Frame_TT'), disabled: !active, onselect: frame },
    { label: l('Reroll'), tip: l('Reroll_TT'), disabled: !sim.shown?.row, onselect: shuffle },
    '-',
    ...playFlags.map(flag),
  ]
  const filters = (): MenuItem[] => [
    { label: l('Tool_Simulation_Filters'), onselect: () => openTool('projectile/filters') },
    ...effectFilters.map(flag),
    '-',
    ...overlays.map(flag),
  ]
</script>

<svelte:document
  onvisibilitychange={() => {
    if (document.hidden && playing) run(pause())
  }}
/>
{#if scene.id === undefined}
  {#if scene.error}<ErrorPanel error={scene.error} onretry={scene.reopen} />{:else}<EmptyState
      title={t('VIEWPORT_Editor_Loading')}
    />{/if}
{:else}
  {#key scene.id}
    <Viewport
      viewport={scene.id}
      menus={{ first, filters, settings: () => controlMenu('projectile') }}
      onended={scene.reopen}
    >
      {#snippet quick()}
        <IconButton
          plain
          icon={playing ? 'Pause' : 'Play'}
          label={playLabel}
          tip={l('Play_Pause_TT', keyText(shortcut))}
          disabled={!active}
          onclick={toggle}
        />
        <IconButton plain icon="Stop" label={l('Stop')} disabled={!active} onclick={stop} />
        <IconButton plain icon="Expand" label={l('Frame')} tip={l('Frame_TT')} disabled={!active} onclick={frame} />
        <IconButton
          plain
          icon="Random"
          label={l('Reroll')}
          tip={l('Reroll_TT')}
          disabled={!sim.shown?.row}
          onclick={shuffle}
        />
        <IconButton plain icon="Sliders" label={l('Tool_Playback')} onclick={() => openTool('projectile/playback')} />
      {/snippet}
      {#snippet lines()}
        {#if sim.shown?.problem}<p>{sim.shown.problem}</p>
        {:else if sim.shown?.row}<p>
            {sim.shown.row.label} · {(status?.time ?? sim.shown.time).toFixed(2)} / {sim.shown.duration.toFixed(2)} s
          </p>{/if}
        {#if damage}<p>{damage.total}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel compact error={scene.error} onretry={scene.refresh} />
        {:else if player?.error}<ErrorPanel compact error={player.error} onretry={scene.refresh} />
        {:else if status?.error}<ErrorPanel compact error={status.error} onretry={scene.refresh} />{/if}
        {#if damage?.anchor}
          <div class="damage" style:left={damage.anchor[0] * 100 + '%'} style:top={damage.anchor[1] * 100 + '%'}>
            {#each damage.lines as [text, rise], i (i)}
              <span style:bottom={rise + i * 18 + 'px'}>{text}</span>
            {/each}
          </div>
        {/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}

<style>
  .damage {
    pointer-events: none;
    position: absolute;
    color: #ffdda0;
    text-shadow: 1px 1px 2px #080506;
    font-variant-numeric: tabular-nums;
  }
  .damage span {
    position: absolute;
    white-space: nowrap;
    transform: translateX(-50%);
  }
</style>
