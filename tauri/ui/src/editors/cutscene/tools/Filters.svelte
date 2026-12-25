<!-- What the cut shows in the viewport, and what it plays (`CutsceneFiltersTool.cs`). The draw groups and what the effects
     are doing come with script-cutscene-viewport. -->
<script lang="ts">
  import { Checkbox, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'

  const scene = [
    ['CutsceneEditor_Load_Map', 'CUTSCENE_FiltersTool_Map'],
    ['CutsceneEditor_Map_Load_Assets', 'CUTSCENE_FiltersTool_Map_Assets'],
    ['CutsceneEditor_Map_Load_Characters', 'CUTSCENE_FiltersTool_Map_Characters'],
    ['CutsceneEditor_Load_Models', 'CUTSCENE_FiltersTool_Models'],
  ] as const
  const overlays = [
    ['CutsceneEditor_Display_Camera_Path', 'CUTSCENE_FiltersTool_Camera_Path'],
    ['CutsceneEditor_Display_Camera', 'CUTSCENE_FiltersTool_Camera'],
    ['CutsceneEditor_Display_Markers', 'CUTSCENE_FiltersTool_Markers', 'CUTSCENE_Menu_Display_Markers_TT'],
    ['CutsceneEditor_Display_Subtitles', 'CUTSCENE_FiltersTool_Subtitles', 'CUTSCENE_Menu_Display_Subtitles_TT'],
    ['CutsceneEditor_Display_Fades', 'CUTSCENE_FiltersTool_Fades'],
    ['CutsceneEditor_Display_Effects', 'CUTSCENE_FiltersTool_Effects'],
  ] as const
  const playback = [
    ['CutsceneEditor_Play_Voices', 'CUTSCENE_FiltersTool_Voices', 'CUTSCENE_Menu_Play_Voices_TT'],
    ['CutsceneEditor_Play_Sounds', 'CUTSCENE_FiltersTool_Sounds', 'CUTSCENE_Menu_Play_Sounds_TT'],
  ] as const
  type Row = (typeof scene | typeof overlays | typeof playback)[number]
  const settings = settingsOf([...scene, ...overlays, ...playback].map(([key]) => key))
  const ofMap = ['CutsceneEditor_Map_Load_Assets', 'CutsceneEditor_Map_Load_Characters']
</script>

{#snippet boxes(rows: readonly Row[])}
  {#each rows as [key, text, tip] (key)}
    <Checkbox
      checked={settings.values[key] ?? false}
      disabled={ofMap.includes(key) && !settings.values.CutsceneEditor_Load_Map}
      onchange={(on) => settings.set({ [key]: on })}
      tip={t(tip ?? `${text}_TT`)}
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
  <Section title={t('CUTSCENE_FiltersTool_Overlays_Header')} tip={t('CUTSCENE_FiltersTool_Overlays_Header_TT')}>
    {@render boxes(overlays)}
  </Section>
  <Section title={t('CUTSCENE_FiltersTool_Playback_Header')} tip={t('CUTSCENE_FiltersTool_Playback_Header_TT')}>
    {@render boxes(playback)}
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
