<!-- How far a task is, and what came of it. -->
<script lang="ts">
  import { ErrorPanel, Progress, t } from '$lib/kit'
  import type { TransferReport } from '../../../bindings/ed-param/data_transfer'
  import Report from './Report.svelte'
  import { reveal } from './reveal.svelte'
  import Section from './Section.svelte'
  import type { Job } from './state.svelte'

  let { job, label }: { job: Job<TransferReport>; label: string } = $props()
</script>

<div {@attach reveal(job)}>
  {#if job.running || job.error || job.result}
    <Section title={t('PARAM_DataTransfer_Header_Result')}>
      {#if job.running}
        <Progress value={job.at?.progress ?? null} {label} message={job.at?.message} oncancel={() => job.cancel()} />
      {:else if job.error}
        <ErrorPanel error={job.error} />
      {:else if job.result}
        <Report report={job.result} />
      {/if}
    </Section>
  {/if}
</div>
