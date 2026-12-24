<!-- What the editor shows (`TimeActFiltersTool.cs`). The settings of the viewport and the playback come with those. -->
<script lang="ts">
  import { Checkbox, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { settingKeys } from '../ui/menus'

  const settings = settingsOf(settingKeys)
</script>

<div class="filters">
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
  .filters {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }
</style>
