<script lang="ts">
  import { useProject } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { openTool, useView } from '$lib/shell'
  import { editorViewport, Viewport } from '$lib/viewport/panels'
  import { controlMenu } from '$lib/viewport/panels/tools'
  import type { FxPicture } from '../../../bindings/ed-fx/viewport'
  import { run } from '../ui/shared.svelte'
  import { filters, l } from './controls'
  import { mountPlayback } from './playback.svelte'

  const api = useProject()
  const view = useView()
  const settings = liveSettings()
  let next = 0
  const scene = editorViewport<FxPicture>({
    api,
    open: () => api.startTask('fx/viewport/open', { view: view.view }).done,
    draw: async (viewport, reload) => {
      // Live edits while a curve key is dragged are coalesced at 15 Hz.
      const delay = next - performance.now()
      if (delay > 0 && !reload) await new Promise((resolve) => setTimeout(resolve, delay))
      next = performance.now() + 1000 / 15
      return api.startTask('fx/viewport/sync', { viewport, reload }).done
    },
    outdated: (event) => {
      if (event.kind === 'settings-changed') {
        if (!event.keys.length || event.keys.some((k) => k.startsWith('GFX_') || k === 'Viewport_Enable_Texturing'))
          return 'reload'
        return event.keys.some(
          (k) =>
            k.startsWith('FxEditor_') ||
            k.startsWith('Viewport_Environment_') ||
            k.startsWith('Viewport_Map_') ||
            k.startsWith('Viewport_GI_') ||
            k === 'Viewport_Render_Mode',
        )
      }
      if (event.kind === 'view-changed')
        return (
          event.project === api.id && event.editor === 'fx' && event.view === view.view && event.change !== 'Closed'
        )
      // Proxy effects can be edited in a different view.
      return (event.kind === 'doc-changed' || event.kind === 'files-changed') && event.project === api.id
    },
  })
  const current = mountPlayback(
    api,
    () => scene.id,
    () => scene.picture,
  )
  const player = $derived(current.active)
  const status = $derived(player?.status)
  const active = $derived(scene.picture?.doc != null)
  const preview = () => openTool('fx/preview')
  function actions(): MenuItem[] {
    return [
      { label: l('Header'), onselect: preview },
      {
        label: l(status?.playing ? 'Pause' : 'Play'),
        tip: l('PlayPause_TT'),
        disabled: !active,
        onselect: () => void player?.send({ kind: 'playing', value: !status?.playing }),
      },
      {
        label: l('Restart'),
        tip: l('Restart_TT'),
        disabled: !active,
        onselect: () => void player?.send({ kind: 'restart' }),
      },
      {
        label: l('Frame'),
        tip: l('Frame_TT'),
        disabled: !active,
        onselect: () => void player?.send({ kind: 'frame', selected: false }),
      },
      {
        label: t('FX_EffectTree_Frame'),
        tip: t('FX_EffectTree_Frame_TT'),
        disabled: !active,
        onselect: () => void player?.send({ kind: 'frame', selected: true }),
      },
    ]
  }
  function displays(): MenuItem[] {
    return Object.entries(filters).map(([label, key]) => ({
      label: l('Display_' + label),
      tip: l('Display_' + label + '_TT'),
      checked: settings.value?.[key] ?? false,
      onselect: () => run(settings.change({ [key]: !settings.value?.[key] })),
    }))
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
      menus={{ first: actions, filters: displays, settings: () => controlMenu('fx') }}
      onended={scene.reopen}
    >
      {#snippet quick()}
        <IconButton
          plain
          icon={status?.playing ? 'Pause' : 'Play'}
          label={l(status?.playing ? 'Pause' : 'Play')}
          disabled={!active}
          onclick={() => void player?.send({ kind: 'playing', value: !status?.playing })}
        />
        <IconButton
          plain
          icon="Repeat"
          label={l('Restart')}
          disabled={!active}
          onclick={() => void player?.send({ kind: 'restart' })}
        />
        <IconButton
          plain
          icon="Expand"
          label={l('Frame')}
          disabled={!active}
          onclick={() => void player?.send({ kind: 'frame', selected: false })}
        />
        <IconButton plain icon="Sliders" label={l('Header')} onclick={preview} />
      {/snippet}
      {#snippet lines()}
        {#if active && status}<p>
            {status.time.toFixed(2)} s · {l('Status_Counts', status.particles, status.nodes)}
          </p>{:else}<p>{l('Status_None')}</p>{/if}
      {/snippet}
      {#snippet children()}
        {#if scene.error}<ErrorPanel compact error={scene.error} onretry={scene.refresh} />
        {:else if player?.error}<ErrorPanel compact error={player.error} onretry={scene.refresh} />
        {:else if status?.error}<ErrorPanel compact error={status.error} onretry={scene.refresh} />{/if}
      {/snippet}
    </Viewport>
  {/key}
{/if}
