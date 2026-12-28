<!-- Writes the selected objects as an OBJ with its materials and textures (`MapExtractionTool.cs`). -->
<script lang="ts">
  import { ApiError, platform, resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    choose,
    ErrorPanel,
    finishEdits,
    Progress,
    Section,
    Select,
    t,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type { Report } from '../../../bindings/ed-maptools/obj'
  import { isOf, run, useMaps } from '../ui/shared.svelte'
  import { exportOf } from './state.svelte'

  const { api, view } = useMaps()
  const shown = $derived(exportOf(api.id, view.view))
  const job = $derived(shown.job)
  const busy = $derived(job.running || shown.confirming)
  const selected = resource(() => api.call('map/extract/selection', { view: view.view }), {
    outdated: (event) =>
      isOf(event, api.id, view.view) ||
      event.kind === 'settings-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id),
  })
  const count = $derived(selected.value?.objects.length ?? 0)

  const settings = settingsOf([
    'MapEditor_MapExtraction_OutputDirectory',
    'MapEditor_MapExtraction_FileName',
    'MapEditor_MapExtraction_IncludeTextures',
    'MapEditor_MapExtraction_IncludeMaterialMaps',
    'MapEditor_MapExtraction_TextureFormat',
    'MapEditor_MapExtraction_CentreAtOrigin',
    'MapEditor_MapExtraction_FlipUVs',
    'MapEditor_MapExtraction_MirrorX',
  ])
  const folder = $derived(settings.values.MapEditor_MapExtraction_OutputDirectory ?? '')
  const formats = ['PNG', 'DDS'] as const

  async function pickFolder() {
    const title = t('MAP_MapExtraction_Set_Output')
    const chosen = await platform.pickFolder({ title, ...(folder ? { folder } : {}) })
    if (chosen !== null) settings.set({ MapEditor_MapExtraction_OutputDirectory: chosen })
  }

  async function write() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    if (busy) return
    const current = view.view
    const at = shown
    at.confirming = true
    const ask = async () => {
      const selection = await api.call('map/extract/selection', { view: current })
      if (shown !== at || !selection.objects.length) return
      const choice = await choose({
        title: t('MAP_MapExtraction_Export'),
        text: t('MAP_Extract_Confirm', selection.objects.length, selection.path),
        choices: [
          { id: 'new', label: t('MAP_Extract_New') },
          { id: 'replace', label: t('MAP_Extract_Replace') },
          { id: 'cancel', label: t('MAP_MapExtraction_Cancel') },
        ],
      })
      if (shown === at && (choice === 'new' || choice === 'replace')) {
        return { view: current, ...selection, replace: choice === 'replace' }
      }
    }
    const request = await ask().finally(() => (at.confirming = false))
    if (!request) return
    at.report = undefined
    at.wasCancelled = false
    let done: Promise<Report | undefined> = Promise.resolve(undefined)
    const isCancelled = (error: unknown) => ApiError.from(error).code === 'Cancelled'
    const failure = await at.job.run((options) => {
      const task = api.startTask('map/extract/export', request, options)
      done = task.done
      return task
    })
    if (failure || at.job.running) return
    at.report = await done.catch((error) => void (at.wasCancelled = isCancelled(error)))
  }
</script>

{#snippet option(
  key: 'IncludeTextures' | 'IncludeMaterialMaps' | 'CentreAtOrigin' | 'FlipUVs' | 'MirrorX',
  text: string,
)}
  <Checkbox
    disabled={busy}
    checked={settings.values[`MapEditor_MapExtraction_${key}`] ?? false}
    onchange={(on) => settings.set({ [`MapEditor_MapExtraction_${key}`]: on })}
    tip={t(`${text}_TT`)}
  >
    {t(text)}
  </Checkbox>
{/snippet}

<div class="page">
  <p>{t('MAP_MapExtraction_Description')}</p>
  {#if selected.error}<ErrorPanel error={selected.error} onretry={selected.refresh} />{/if}
  <Section title={t('MAP_MapExtraction_Selection_Header')} tip={t('MAP_MapExtraction_Selection_Header_TT')}>
    <p>{count ? t('MAP_MapExtraction_Selection_Count', count) : t('MAP_MapExtraction_Selection_None')}</p>
  </Section>
  <Section title={t('MAP_MapExtraction_Output_Header')} tip={t('MAP_MapExtraction_Output_Header_TT')}>
    <div {@attach tooltip(t('MAP_MapExtraction_Output_Input_TT'))}>
      <TextField
        disabled={busy}
        value={folder}
        oncommit={(typed) => settings.set({ MapEditor_MapExtraction_OutputDirectory: typed })}
        label={t('MAP_MapExtraction_Output_Header')}
      />
    </div>
    <div class="buttons">
      <Button disabled={busy} onclick={() => run(pickFolder())} tip={t('MAP_MapExtraction_Set_Output_TT')}>
        {t('MAP_MapExtraction_Set_Output')}
      </Button>
      <Button
        disabled={!folder.trim()}
        onclick={() => run(platform.openFolder(folder))}
        tip={t('MAP_MapExtraction_Open_Output_TT')}
      >
        {t('MAP_MapExtraction_Open_Output')}
      </Button>
    </div>
  </Section>
  <Section title={t('MAP_MapExtraction_File_Name_Header')} tip={t('MAP_MapExtraction_File_Name_Header_TT')}>
    <div {@attach tooltip(t('MAP_MapExtraction_File_Name_Input_TT'))}>
      <TextField
        disabled={busy}
        value={settings.values.MapEditor_MapExtraction_FileName ?? ''}
        oncommit={(typed) => settings.set({ MapEditor_MapExtraction_FileName: typed })}
        label={t('MAP_MapExtraction_File_Name_Header')}
      />
    </div>
  </Section>
  <Section title={t('MAP_MapExtraction_Textures_Header')} tip={t('MAP_MapExtraction_Textures_Header_TT')}>
    {@render option('IncludeTextures', 'MAP_MapExtraction_Include_Textures')}
    {#if settings.values.MapEditor_MapExtraction_IncludeTextures}
      {@render option('IncludeMaterialMaps', 'MAP_MapExtraction_Include_Material_Maps')}
      <div>
        <Select
          disabled={busy}
          value={String(settings.values.MapEditor_MapExtraction_TextureFormat ?? 0)}
          options={formats.map((format, value) => ({
            value: String(value),
            label: t(`MAP_MapExtraction_Format_${format}`),
          }))}
          onselect={(value) => settings.set({ MapEditor_MapExtraction_TextureFormat: Number(value) })}
          label={t('MAPOBJ_Format')}
          tip={t('MAP_MapExtraction_Format_TT')}
        />
      </div>
    {/if}
  </Section>
  <Section title={t('MAP_MapExtraction_Options_Header')} tip={t('MAP_MapExtraction_Options_Header_TT')}>
    {@render option('CentreAtOrigin', 'MAP_MapExtraction_Centre')}
    {@render option('FlipUVs', 'MAP_MapExtraction_Flip_UVs')}
    {@render option('MirrorX', 'MAP_MapExtraction_Mirror_X')}
  </Section>
  <Section title={t('MAP_MapExtraction_Actions_Header')} tip={t('MAP_MapExtraction_Actions_Header_TT')}>
    <div>
      <Button
        primary
        disabled={busy || !folder.trim() || (!count && t('MAP_MapExtraction_Selection_None'))}
        onclick={() => run(write())}
        tip={t('MAP_MapExtraction_Export_TT')}
      >
        {t('MAP_MapExtraction_Export')}
      </Button>
    </div>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('MAP_MapExtraction_Progress_Header')}
        message={job.info?.message ?? ''}
        oncancel={() => job.cancel()}
      />
    {:else if job.error}
      <ErrorPanel error={job.error} compact />
    {:else if shown.wasCancelled}
      <p role="status">{t('MAP_MapExtraction_Cancelled')}</p>
    {:else if shown.report}
      <p class="report" role="status">{shown.report.text}</p>
      {#if shown.report.warnings.length}
        <ul class="kit-selectable">
          {#each shown.report.warnings as note, index (index)}<li>{note}</li>{/each}
        </ul>
      {/if}
    {/if}
  </Section>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    height: 100%;
    padding: 0.6rem;
    overflow: auto;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .report {
    white-space: pre-line;
  }
  ul {
    max-height: 14rem;
    margin: 0;
    padding-left: 1.2rem;
    overflow: auto;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
</style>
