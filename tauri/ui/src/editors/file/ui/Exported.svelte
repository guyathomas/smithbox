<!-- The export on its way, or how the last one went. -->
<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Progress, t } from '$lib/kit'
  import { run, type Files } from './shared.svelte'

  let { files }: { files: Files } = $props()

  const { shared } = $derived(files)
  const job = $derived(shared.exporting)
  const result = $derived(shared.result)
</script>

{#if job.running}
  <div class="part">
    <Progress
      value={job.info?.progress ?? null}
      label={t('FILE_Tools_File_Exporter_Header')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  </div>
{:else if job.error}
  <div class="part line">
    <ErrorPanel error={job.error} compact />
    <IconButton plain icon="Times" label={t('FILE_Export_Dismiss')} onclick={() => (job.error = undefined)} />
  </div>
{:else if result}
  <div class="part">
    <div class="line">
      <span role="status">{result.message}</span>
      <Button
        tip={t('FILE_FileExporter_Open_Export_Dir_Action_TT')}
        onclick={() => run(platform.openFolder(result.folder))}
      >
        {t('FILE_FileExporter_Open_Export_Dir_Action')}
      </Button>
      <IconButton plain icon="Times" label={t('FILE_Export_Dismiss')} onclick={() => (shared.result = undefined)} />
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
    flex: none;
    padding: 0.4rem;
    border-top: 1px solid var(--kit-line);
  }

  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  span {
    min-width: 0;
    overflow-wrap: anywhere;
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
