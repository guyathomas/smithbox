<!-- What the editor shows (`TimeActFiltersTool.cs`). -->
<script lang="ts">
  import { Checkbox, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { settingKeys } from '../ui/menus'
  import { display, filters, playback } from '../viewport/filters'
  import { useTransport } from '../viewport/transport.svelte'

  const settings = settingsOf(settingKeys)
  const viewport = filters()
  const transport = useTransport()
  const picture = $derived(transport.active?.picture)
  const media = $derived(transport.active?.status?.media)
</script>

<div class="filters">
  <p>{t('TAE_FiltersTool_Hint')}</p>
  {#each [{ section: 'Playback', items: playback }, { section: 'Viewport', items: display }] as group (group.section)}
    <Section
      title={t('TAE_FiltersTool_' + group.section + '_Header')}
      tip={t('TAE_FiltersTool_' + group.section + '_Header_TT')}
    >
      {#each group.items as [key, label] (key)}
        <Checkbox
          checked={viewport.settings.values[key] ?? false}
          tip={t(label + '_TT')}
          onchange={() => viewport.toggle(key)}
        >
          {t(label)}
        </Checkbox>
        {#if key === 'TimeActEditor_Display_Effects' && viewport.settings.values[key] && picture}
          {#if !picture.effectsAvailable}
            <p>{t('TAE_FiltersTool_Effects_No_Fx')}</p>
          {:else if picture.animation && media}
            <p>
              {media.cues
                ? t('TAE_FiltersTool_Effects_Status', media.cues, media.running, media.particles, media.missing)
                : t('TAE_FiltersTool_Effects_None')}
            </p>
          {/if}
        {/if}
      {/each}
    </Section>
  {/each}
  <Section title={t('TAE_FiltersTool_Graph_Header')} tip={t('TAE_FiltersTool_Graph_Header_TT')}>
    <Checkbox
      checked={settings.values.TimeActEditor_Graph_Display_Outside_Playback ?? true}
      onchange={(on) => settings.set({ TimeActEditor_Graph_Display_Outside_Playback: on })}
      tip={t('TAE_Editor_Options_Outside_Playback_TT')}
    >
      {t('TAE_Editor_Options_Outside_Playback')}
    </Checkbox>
    <Checkbox
      checked={settings.values.TimeActEditor_Graph_Display_Event_Names ?? true}
      onchange={(on) => settings.set({ TimeActEditor_Graph_Display_Event_Names: on })}
      tip={t('TAE_Editor_Options_Event_Names_TT')}
    >
      {t('TAE_Editor_Options_Event_Names')}
    </Checkbox>
  </Section>
  <Section title={t('TAE_FiltersTool_Lists_Header')} tip={t('TAE_FiltersTool_Lists_Header_TT')}>
    <Checkbox
      checked={settings.values.TimeActEditor_Display_Vanilla_Markers ?? true}
      onchange={(on) => settings.set({ TimeActEditor_Display_Vanilla_Markers: on })}
      tip={t('TAE_Editor_Options_Vanilla_Markers_TT')}
    >
      {t('TAE_Editor_Options_Vanilla_Markers')}
    </Checkbox>
  </Section>
</div>

<style>
  p {
    margin: 0.2rem 0;
    color: var(--kit-muted);
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }
</style>
