<script lang="ts">
  import { EmptyState, Menu, t, Toolbar } from '$lib/kit'
  import AnimationPanel from '$lib/preview/AnimationPanel.svelte'
  import Part from '$lib/viewport/panels/Part.svelte'
  import { useCharacter, characters } from './session.svelte'
  import Choices from './Choices.svelte'
  import Quick from './Quick.svelte'

  const viewer = useCharacter()
  const available = characters(viewer.api)
  const player = $derived(viewer.player)
  const shown = $derived(viewer.picture)
  const items = $derived((shown?.clips ?? []).map(({ animation, clip }) => ({ id: animation, alias: clip })))
  const alias = $derived(available.value?.find(({ name }) => name === shown?.character)?.alias)
</script>

<Toolbar label={t('BHV_Viewport_Menu')}>
  <Menu plain label={t('BHV_Viewport_Menu')} icon="Cog" items={viewer.menu} />
  <Quick {viewer} />
</Toolbar>
{#if !shown}
  <EmptyState title={t('VIEWPORT_Editor_Loading')} />
{:else}
  <div class="details">
    {#if shown.character}
      <p>{t('BHV_Viewer_Character', alias ? shown.character + ' <' + alias + '>' : shown.character)}</p>
      {#if shown.requested && shown.missing}
        <p class="warning">{t('BHV_Viewer_Animation_Missing', shown.requested, shown.character)}</p>
      {:else if shown.warning}
        <p class="warning">{shown.warning}</p>
      {/if}
    {:else}<p>{t('BHV_Viewer_No_Character')}</p>{/if}
    <Part title={t('BHV_Viewer_Selection_Clips', items.length)} tip={t('BHV_Viewer_Selection_Clips_TT')}>
      {#if items.length}
        <div class="selection" style:height={Math.min(items.length, 8) * 1.75 + 0.25 + 'rem'}>
          <Choices
            {items}
            chosen={shown.requested}
            disabled={!shown.character}
            select={(animation) => viewer.send({ kind: 'Play', animation })}
          />
        </div>
      {:else}<p>{t('BHV_Viewer_Selection_Clips_None')}</p>{/if}
    </Part>
    {#if shown.character && player}
      {#if player.status?.supported === false}<p>{t('BHV_Viewer_Unsupported_Game')}</p>
      {:else}
        <div class="catalog">
          {#key player}
            <AnimationPanel
              {player}
              onroot={(enabled) => viewer.settings.set({ BehaviorEditor_Viewport_Root_Motion: enabled })}
            />
          {/key}
        </div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .details {
    overflow: auto;
    padding: 0.45rem;
    flex: 1;
  }
  .details p {
    margin: 0.25rem 0;
    overflow-wrap: anywhere;
  }
  .selection {
    min-height: 2rem;
  }
  .warning {
    color: var(--kit-warning);
  }
  .catalog {
    min-height: 15rem;
    height: 100%;
  }
</style>
