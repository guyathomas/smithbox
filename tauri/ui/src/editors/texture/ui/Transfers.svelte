<!-- The import or export on its way, or how the last one went (`TextureExportModal.cs`). -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Progress, t } from '$lib/kit'
  import { run, type Shared } from './shared.svelte'

  let { shared }: { shared: Shared } = $props()

  const { importing, exporting } = $derived(shared)
  const jobs = $derived([
    { job: importing, label: t('TEXVIEW_TexImport_Header') },
    { job: exporting, label: t('TEXVIEW_TexExport_Header_Data_Export') },
  ])
  const result = $derived(shared.result)
</script>

{#each jobs as { job, label } (label)}
  {#if job.running}
    <div class="part">
      <Progress value={job.info?.progress ?? null} {label} message={job.info?.message} oncancel={() => job.cancel()} />
    </div>
  {:else if job.error}
    <div class="part line">
      <ErrorPanel error={job.error} compact />
      <IconButton plain icon="Times" label={t('TEXVIEW_Transfer_Dismiss')} onclick={() => (job.error = undefined)} />
    </div>
  {/if}
{/each}
{#if result}
  <div class="part">
    <div class="line">
      <span role="status">{result.message}</span>
      {#if result.folder}
        {const folder = $derived(result.folder)}
        <Button tip={folder} onclick={() => run(platform.openFolder(folder))}>
          {t('TEXVIEW_TexExport_Action_Open_Export_Folder')}
        </Button>
      {/if}
      <IconButton
        plain
        icon="Times"
        label={t('TEXVIEW_Transfer_Dismiss')}
        onclick={() => (shared.result = undefined)}
      />
    </div>
    {#if result.failed.length}
      <ul>
        {#each result.failed as line, index (index)}<li>{line}</li>{/each}
      </ul>
    {/if}
  </div>
{/if}

<style>
  .part {
    padding: 0.4rem;
    border-top: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  ul {
    max-height: 8rem;
    margin: 0.3rem 0 0;
    padding-left: 1.2rem;
    overflow: auto;
    color: var(--ImGui_Invalid_Text_Color);
  }

  li {
    overflow-wrap: anywhere;
  }
</style>
