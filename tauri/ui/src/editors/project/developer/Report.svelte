<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Progress, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { DeveloperReport } from '../../../bindings/ed-tools/developer'
  import type { Worker } from './worker.svelte'
  let { job }: { job: Worker } = $props()
  let sizeOnly = $state(false)
  let count = $state(100)
  const result = $derived(job.result)
  const sizes = $derived(result?.issues.some((issue) => issue.bytes !== null))
  function differences(data: DeveloperReport) {
    return sizeOnly && sizes ? data.issues.filter(({ bytes }) => !bytes || bytes[0] !== bytes[1]) : data.issues
  }
  $effect(() => {
    if (job.running) {
      sizeOnly = false
      count = 100
    }
  })
</script>

{#if job.running}
  <Progress
    value={job.info?.progress ?? null}
    label={t('DEV_Progress')}
    message={job.info?.message}
    oncancel={() => job.cancel()}
  />
{:else if job.error}
  <ErrorPanel error={job.error} />
{:else if result}
  {const entries = $derived(differences(result))}
  <div class="result kit-selectable">
    <strong role="status">
      {t('DEV_Summary', result.checked, result.changed, result.outputs.length, result.issues.length)}
    </strong>
    {#if sizes}
      <Checkbox checked={sizeOnly} onchange={(next) => (sizeOnly = next)}>
        {t('DEV_Tool_Display_Size_Diffs_Only')}
      </Checkbox>
    {/if}
    {#if result.clipboard}
      <Button onclick={() => void platform.writeClipboard(result.clipboard ?? '').catch(report)}>
        {t('DEV_Copy_Report')}
      </Button>
      <pre>{result.clipboard}</pre>
    {/if}
    {#each result.outputs.slice(0, count) as path}
      <code>{path}</code>
    {/each}
    {#each entries.slice(0, count) as issue}
      <div class="issue">
        <code>{issue.name}</code>
        {#if issue.bytes}
          <span>{t('DEV_Tool_Source_Bytes', issue.bytes[0])}</span>
          <span>{t('DEV_Tool_Write_Bytes', issue.bytes[1])}</span>
          <span>{t('DEV_Tool_Byte_Difference', issue.bytes[1] - issue.bytes[0])}</span>
        {:else}
          <span>{issue.detail}</span>
        {/if}
      </div>
    {/each}
    {#if result.outputs.length > count || entries.length > count}
      <Button onclick={() => (count += 100)}>{t('DEV_Show_More')}</Button>
    {/if}
  </div>
{/if}

<style>
  .result {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: var(--kit-gap);
    padding-block: 0.4rem;
    overflow-wrap: anywhere;
  }
  .issue {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.3rem 1rem;
    border-top: 1px solid var(--kit-line);
    padding-top: 0.4rem;
  }
  .issue code {
    min-width: 10rem;
  }
  pre {
    max-height: 18rem;
    max-width: 100%;
    overflow: auto;
    margin: 0;
  }
</style>
