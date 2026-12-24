<!-- What the editor shows (`TimeActFiltersTool.cs`). The settings of the timeline and the viewport come with those. -->
<script lang="ts">
  import { Checkbox, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'

  const settings = settingsOf(['TimeActEditor_Display_Vanilla_Markers'])
</script>

<div class="filters">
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
