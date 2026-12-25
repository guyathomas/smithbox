<!-- Checks files for what makes the game crash (`HavokBehaviorProblemsTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { useBehavior } from '../ui/shared.svelte'
  import Scan from './Scan.svelte'
  import { formsOf } from './state.svelte'

  const behavior = useBehavior()
  const { api, of, info } = behavior
  const form = formsOf(api.id, of.view).problems

  function start() {
    const args = { ...of, scope: form.scope }
    void form.job.run((options) => api.startTask('behavior/check', args, options))
  }

  // The file that is shown is checked at once, as that is quick
  const last = resource(() => api.call('behavior/scan', { ...of, tool: 'Problems' }))
  const shown = $derived(form.scope === 'File' ? info.value?.doc : undefined)
  $effect(() => {
    if (!last.value || shown === undefined || form.checked === shown) return
    const isKnown = form.checked === undefined && last.value.scope === 'File' && last.value.doc === shown
    form.checked = shown
    if (!isKnown) start()
  })
</script>

<Scan
  {behavior}
  {form}
  texts="HAVOK_ProblemsTool"
  tip={(text, object) =>
    `${text}\n\n${object ? t('HAVOK_ProblemsView_Entry_TT', object.trim()) : t('HAVOK_Scan_Result_TT')}`}
  notRun={form.scope === 'File' ? '' : t('HAVOK_ProblemsView_Not_Run')}
>
  {#snippet buttons(blocked)}
    {const tip = $derived(form.scope === 'File' ? 'HAVOK_ProblemsView_Check_TT' : 'HAVOK_ProblemsView_Check_Scope_TT')}
    <Button primary onclick={start} disabled={blocked} tip={t(tip)}>{t('HAVOK_ProblemsView_Check')}</Button>
  {/snippet}
  {#snippet summary({ count, files, scope })}
    {#if !count}
      <p class="good">{t('HAVOK_ProblemsView_None')}</p>
    {:else}
      <p class="warning">
        {scope === 'File' ? t('HAVOK_ProblemsView_Count', count) : t('HAVOK_ProblemsView_Count_Files', count, files)}
      </p>
    {/if}
  {/snippet}
</Scan>
