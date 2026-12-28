<!-- What the cut shows in the viewport, and what it plays (CutsceneFiltersTool.cs). -->
<script lang="ts">
  import { Checkbox, Section, t } from '$lib/kit'
  import { display, overlays, playback, scene, type Row } from '../viewport/display'
  import Groups from '../viewport/Groups.svelte'
  import { useScene } from '../viewport/live.svelte'

  const options = display()
  const live = useScene()
  const picture = $derived(live.active?.picture)
  const stats = $derived(live.active?.overlay?.effects)
</script>

{#snippet boxes(rows: readonly Row[])}
  {#each rows as [key, text, , tip] (key)}
    <Checkbox
      checked={options.checked(key)}
      disabled={options.disabled(key)}
      onchange={() => options.toggle(key)}
      tip={t(tip ?? text + '_TT')}
    >
      {t(text)}
    </Checkbox>
  {/each}
{/snippet}

<div class="filters">
  <p>{t('CUTSCENE_FiltersTool_Hint')}</p>
  <Section title={t('CUTSCENE_FiltersTool_Scene_Header')} tip={t('CUTSCENE_FiltersTool_Scene_Header_TT')}>
    {@render boxes(scene)}
  </Section>
  <Section title={t('CUTSCENE_FiltersTool_Draw_Groups_Header')} tip={t('CUTSCENE_FiltersTool_Draw_Groups_Header_TT')}>
    {#if live.active && picture?.scenery}
      <Groups map={picture.scenery} choose={live.active.choose} />
    {:else}<p>{t('CUTSCENE_FiltersTool_Groups_No_Map')}</p>{/if}
  </Section>
  <Section title={t('CUTSCENE_FiltersTool_Overlays_Header')} tip={t('CUTSCENE_FiltersTool_Overlays_Header_TT')}>
    {@render boxes(overlays)}
    {#if options.checked('CutsceneEditor_Display_Effects') && picture?.cut != null}
      {#if picture.effects === null}<p>{t('CUTSCENE_FiltersTool_Effects_No_Fx')}</p>
      {:else if !picture.effects}<p>{t('CUTSCENE_FiltersTool_Effects_None')}</p>
      {:else if stats}<p>
          {t('CUTSCENE_FiltersTool_Effects_Status', picture.effects, stats.active, stats.particles, stats.missing)}
        </p>{/if}
    {/if}
  </Section>
  <Section title={t('CUTSCENE_FiltersTool_Playback_Header')} tip={t('CUTSCENE_FiltersTool_Playback_Header_TT')}>
    {@render boxes(playback)}
    {#if (options.checked('CutsceneEditor_Play_Voices') || options.checked('CutsceneEditor_Play_Sounds')) && picture?.cut != null && !picture.audio}
      <p>{t('CUTSCENE_FiltersTool_No_Sound')}</p>
    {/if}
  </Section>
</div>

<style>
  .filters {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }
  p {
    margin: 0;
  }
</style>
