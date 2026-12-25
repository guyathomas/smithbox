<!-- The models that use the selected material, from a scan of all of them (`MatUsedByTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Progress, Rows, Section, t, tooltip } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import { isScanEvent, run, useMaterials } from '../ui/shared.svelte'

  const materials = useMaterials()
  const { api } = materials
  const job = materials.shared.usageScan
  const name = $derived(materials.panel?.shortName ?? null)

  const outdated = { outdated: (event: Parameters<typeof isScanEvent>[0]) => isScanEvent(event, api.id) }
  const usage = resource(() => api.call('material/usage'), outdated)
  const hasScan = $derived(!!usage.value?.scannedAt)
  const answer = resource(
    async () => (name !== null && hasScan ? { name, all: await api.call('material/usage/of', { name }) } : undefined),
    outdated,
  )
  const uses = $derived(answer.value?.name === name ? answer.value.all : undefined)

  const scan = () => void job.run((options) => api.startTask('material/usage/scan', undefined, options))
</script>

{#snippet use(at: number)}
  {const model = $derived(uses?.[at])}
  {#if model}
    <span {@attach tooltip(t('MAT_UsedBy_Open_TT', model.container))}>
      <Button plain onclick={() => run(navigate(`model/load/${model.container_name}/${model.kind}`, api.id))}>
        {model.kind}: {model.container_name}{model.flver === model.container_name ? '' : ` · ${model.flver}`}
      </Button>
    </span>
  {/if}
{/snippet}

<div class="page">
  <p class="muted">{t('MAT_UsedBy_Not_Scanned')}</p>
  <Section title={t('MAT_UsedByTool_Scan_Header')} tip={t('MAT_UsedByTool_Scan_Header_TT')}>
    {#if job.running}
      <Progress
        value={job.info?.progress ?? null}
        label={t('MAT_UsedBy_Scan')}
        message={job.info?.message}
        oncancel={() => job.cancel()}
      />
    {:else}
      {#if job.error}<p class="error" role="alert">{job.error.message}</p>{/if}
      {#if usage.value?.scannedAt}
        <p>{t('MAT_UsedBy_Scanned_At', new Date(usage.value.scannedAt).toLocaleString(), usage.value.flvers)}</p>
        {#if usage.value.isStale}<p class="error">{t('MAT_UsedBy_Stale')}</p>{/if}
      {/if}
      <div>
        <Button tip={t('MAT_UsedBy_Scan_TT')} onclick={scan}>
          {t(hasScan ? 'MAT_UsedBy_Rescan' : 'MAT_UsedBy_Scan')}
        </Button>
      </div>
    {/if}
  </Section>
  <Section title={t('MAT_UsedByTool_Models_Header')} tip={t('MAT_UsedByTool_Models_Header_TT')}>
    {#if name === null}
      <p class="muted">{t('MAT_Tool_No_Material')}</p>
    {:else if usage.value && !hasScan}
      <p class="muted">{t('MAT_UsedByTool_Needs_Scan')}</p>
    {:else if answer.error}
      <ErrorPanel error={answer.error} compact onretry={answer.refresh} />
    {:else if uses}
      <p>{t('MAT_UsedByTool_Count', name, uses.length)}</p>
      {#if uses.length}
        <div class="models">
          <Rows count={uses.length} row={use} aria-label={t('MAT_UsedByTool_Models_Header')} />
        </div>
      {/if}
    {/if}
  </Section>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  .models {
    display: grid;
    height: 24rem;
    border: 1px solid var(--kit-line);
    resize: vertical;
    overflow: hidden;
  }

  p {
    margin: 0 0 0.3rem;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
