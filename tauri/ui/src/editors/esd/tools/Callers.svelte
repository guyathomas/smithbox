<!-- Used By: the commands that run the machine of the view (`EsdCalledByTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, Section, t } from '$lib/kit'
  import { statesOutdated, useEsd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import Tool from './Tool.svelte'

  const esd = useEsd()
  const { api, view } = esd
  const answer = resource(() => api.call('esd/callers', { view: view.view }), {
    outdated: statesOutdated(api.id, () => view.view),
  })
  const shown = $derived(answer.value)
</script>

<Tool hint={t('ESD_CalledByTool_Hint')}>
  {#if answer.error}<ErrorPanel error={answer.error} compact onretry={answer.refresh} />{/if}
  {#if shown}
    {const title = $derived(t('ESD_CalledByTool_Callers_Header', shown.machine, shown.found))}
    <Section {title} tip={t('ESD_CalledByTool_Callers_Header_TT')} fill={shown.found > 0}>
      {#if shown.found}
        <Result {esd} source="esd/callers" label={title} />
      {:else}
        <p>{t(shown.isSub ? 'ESD_CalledByTool_None_Sub' : 'ESD_CalledByTool_None_Entry')}</p>
      {/if}
    </Section>
  {:else if shown === null}
    <p>{t('ESD_States_No_Machine')}</p>
  {/if}
</Tool>
