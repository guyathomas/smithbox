<script lang="ts">
  import { platform, resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, finishEdits, Progress, Section, TextField, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { report } from '$lib/shell'
  import { snapshots } from './state.svelte'

  const api = useProject()
  const run = snapshots(api.id)
  const answer = resource(() => api.call('model/snapshots/plan'), { outdated: () => false })
  const plan = $derived(answer.value)
  const settings = liveSettings()
  const folder = $derived(settings.value?.ModelEditor_RenderSnapshot_Folder ?? '')
  const busy = $derived(run.job.running)
  const failures = $derived(run.result?.results.filter((r) => r.Outcome !== 'ok') ?? [])
  const reason = $derived(
    !plan || answer.error
      ? t('MODEL_RenderSnapshot_Block_No_Set')
      : !folder.trim()
        ? t('MODEL_RenderSnapshot_Block_No_Folder')
        : undefined,
  )
  let save: Promise<void> | undefined

  function update(value: string) {
    save = settings.change({ ModelEditor_RenderSnapshot_Folder: value })
    return save
  }

  async function choose() {
    const path = await platform.pickFolder({
      title: t('MODEL_RenderSnapshot_Folder_Header'),
      ...(folder ? { folder } : {}),
    })
    if (path !== null) await update(path)
  }

  async function capture() {
    finishEdits()
    await save
    if (!reason) await run.start(api)
  }
</script>

<div class="snapshots">
  <Section title={t('MODEL_RenderSnapshot_Set_Header')}>
    {#if answer.error}
      <ErrorPanel error={answer.error} compact />
    {:else if plan}
      <strong>{plan.game}</strong>
      <p>
        {t('MODEL_RenderSnapshot_Set_Summary', plan.entries.length, plan.size[0], plan.size[1], plan.yaw, plan.pitch)}
      </p>
      <details>
        <summary>{plan.source}</summary>
        <ul>
          {#each plan.entries as entry (entry.output)}
            <li>
              <b>{entry.output}</b>{#if entry.shows}<p>{entry.shows}</p>{/if}
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    <Button disabled={busy || answer.loading} onclick={answer.refresh} tip={t('MODEL_RenderSnapshot_Reload_Set_TT')}>
      {t('MODEL_RenderSnapshot_Reload_Set')}
    </Button>
  </Section>
  <Section title={t('MODEL_RenderSnapshot_Folder_Header')}>
    {#if settings.error}<ErrorPanel error={settings.error} compact />{/if}
    <TextField
      value={folder}
      disabled={busy}
      oncommit={update}
      label={t('MODEL_RenderSnapshot_Folder_Header')}
      placeholder={t('MODEL_Output_Dir_Hint')}
    />
    <div class="actions">
      <Button disabled={busy} onclick={() => void choose().catch(report)}>
        {t('MODEL_ModelExport_SetOutputDirectory')}
      </Button>
      <Button disabled={!folder.trim()} onclick={() => void platform.openFolder(folder).catch(report)}>
        {t('MODEL_ModelExport_OpenOutputDirectory')}
      </Button>
    </div>
  </Section>
  <Section title={t('MODEL_RenderSnapshot_Actions_Header')}>
    {#if reason && !busy && !answer.loading}<p>{reason}</p>{/if}
    <Button
      primary
      disabled={busy || answer.loading || reason || false}
      onclick={() => void capture().catch(report)}
      tip={t('MODEL_RenderSnapshot_Capture_TT')}
    >
      {t('MODEL_RenderSnapshot_Capture')}
    </Button>
    {#if busy}
      <Progress
        value={run.job.info?.progress ?? null}
        label={t('MODEL_RenderSnapshot_Progress_Header')}
        message={run.job.info?.message}
      />
      <Button onclick={() => run.job.cancel()} tip={t('MODEL_RenderSnapshot_Cancel_TT')}>
        {t('MODEL_RenderSnapshot_Cancel')}
      </Button>
    {:else if run.job.error}
      <ErrorPanel error={run.job.error} compact />
    {:else if run.cancelled}
      <p>{t('MODEL_RenderSnapshot_Status_Cancelled')}</p>
    {:else if run.result}
      <p>
        {t(
          'MODEL_RenderSnapshot_Status_Done',
          run.result.results.length - failures.length,
          run.result.results.length,
          run.result.folder,
        )}
      </p>
      {#each failures as failed (failed.Image)}
        <p class="problem">{t('MODEL_RenderSnapshot_Failed_Entry', failed.Container, failed.Outcome)}</p>
      {/each}
    {/if}
  </Section>
</div>

<style>
  .snapshots {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.6rem;
    min-width: 0;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  p,
  ul {
    margin: 0;
  }
  ul {
    padding-left: 1.2rem;
  }
  li {
    margin-top: 0.4rem;
  }
  summary,
  li p {
    font-size: var(--kit-small);
    color: var(--kit-muted);
  }
  summary {
    cursor: pointer;
  }
  .problem {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
