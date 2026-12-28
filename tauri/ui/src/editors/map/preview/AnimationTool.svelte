<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, EmptyState, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { useViewport } from '$lib/viewport/panels/active.svelte'
  import SettingCheck from '$lib/viewport/panels/SettingCheck.svelte'
  import AnimationPanel from '$lib/preview/AnimationPanel.svelte'
  import { transportFor } from '$lib/preview/animation.svelte'

  const api = useProject()
  const viewport = useViewport()
  const settings = liveSettings()
  const player = $derived(transportFor(api, viewport.id))
  const busy = $derived(player?.batch || player?.stopping)

  function play(scope: 'Characters' | 'Assets') {
    if (!player || busy) return
    return player.start(api.startTask('map/viewport/poses', { viewport: player.viewport, scope, hold: false }))
  }
</script>

{#if player}
  {#key player}
    <AnimationPanel {player}>
      {#snippet actions()}
        <div class="tools">
          <Button disabled={busy} onclick={() => play('Characters')}>{t('PREVIEW_Animation_PlayIdles')}</Button>
          <Button disabled={busy} onclick={() => play('Assets')}>{t('PREVIEW_Animation_PlayPoses')}</Button>
        </div>
        <SettingCheck {settings} name="MapEditor_Hold_Idle_Poses_On_Load" text="PREVIEW_Animation_OnLoad" />
      {/snippet}
    </AnimationPanel>
  {/key}
{:else}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{/if}

<style>
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
