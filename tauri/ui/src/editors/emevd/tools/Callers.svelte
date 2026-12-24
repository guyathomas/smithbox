<!-- Used By: the lines that start the event of the view (`EmevdCalledByTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Section, t } from '$lib/kit'
  import { scriptOutdated, useEmevd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import { formsOf } from './state.svelte'
  import Tool from './Tool.svelte'
  import Working from './Working.svelte'

  const { api, view } = useEmevd()
  const job = $derived(formsOf(api.id, view.view).calling)
  const changed = scriptOutdated(api.id, () => view.view)
  const answer = resource(
    () => {
      void job.round
      return api.call('emevd/callers', { view: view.view })
    },
    // Another event is a change of the selection
    { outdated: (event) => changed(event) || (event.kind === 'view-changed' && event.view === view.view) },
  )
  const shown = $derived(answer.value)
  const find = () => void job.run((options) => api.startTask('emevd/callers/find', { view: view.view }, options))
</script>

<Tool hint={t('EMEVD_CalledByTool_Hint')}>
  {#if shown}
    <Section title={t('EMEVD_CalledByTool_Event_Header')} tip={t('EMEVD_CalledByTool_Event_Header_TT')}>
      <p>{t(`EMEVD_CalledByTool_Scope_${shown.shared ? 'All' : 'File'}`, shown.event, shown.file)}</p>
    </Section>
    {#if shown.shared}
      <div>
        <Button tip={t('EMEVD_CalledByTool_Find_TT')} onclick={find}>{t('EMEVD_CalledByTool_Find')}</Button>
      </div>
    {/if}
  {:else if shown === null}
    <p>{t('EMEVD_CalledByTool_No_Event')}</p>
  {/if}
  <Working {job} label={t('EMEVD_CalledByTool_Header')} error={answer.error} />
  {#if shown && shown.found !== null}
    {const title = $derived(t('EMEVD_CalledByTool_Results_Header'))}
    <Section {title} tip={t('EMEVD_CalledByTool_Results_Header_TT')} fill={shown.found > 0}>
      <p role="status">
        {t('EMEVD_Scan_Results_Done', shown.found, t('EMEVD_CalledByTool_Subject', shown.id))}
      </p>
      {#if shown.found}<Result source="emevd/callers" label={title} args={{ run: shown.run }} />{/if}
    </Section>
  {/if}
</Tool>
