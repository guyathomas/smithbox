<!-- How far the look through all effects is, or why there is none. -->
<script lang="ts">
  import { Button, ErrorPanel, Progress, t } from '$lib/kit'
  import type { Effects } from './shared.svelte'

  let { effects }: { effects: Effects } = $props()
  const job = $derived(effects.shared.lookups)
</script>

{#if job.running}
  <Progress
    value={job.info?.progress ?? null}
    label={t('FX_List_Scanning')}
    message={job.info?.message}
    oncancel={() => job.cancel()}
  />
{:else if effects.info.value && !effects.info.value.isScanned}
  {#if job.error}<ErrorPanel error={job.error} compact />{/if}
  <div>
    <Button tip={t('FX_ReferencesTool_Scan_Effects_TT')} onclick={effects.scan}>{t('FX_EffectList_Scan')}</Button>
  </div>
{/if}
