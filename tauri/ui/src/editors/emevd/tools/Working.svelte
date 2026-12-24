<!-- How far a search is, and why it failed. -->
<script lang="ts">
  import { ErrorPanel, Progress } from '$lib/kit'
  import type { Job } from '$lib/shell'

  let { job, label, error }: { job: Job; label: string; error?: unknown } = $props()
</script>

{#if job.running}
  <Progress value={job.info?.progress ?? null} {label} message={job.info?.message} oncancel={() => job.cancel()} />
{/if}
{#if error ?? job.error}<ErrorPanel error={error ?? job.error} compact />{/if}
