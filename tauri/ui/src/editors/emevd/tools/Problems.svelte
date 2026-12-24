<!-- Problems: what the checks say about the file of the view, as it is now (`EmevdProblemsTool.cs`). -->
<script lang="ts">
  import { resource, type ListRow } from '$lib/api'
  import { ErrorPanel, SearchField, Section, t, tooltip } from '$lib/kit'
  import { scriptOutdated, useEmevd } from '../ui/shared.svelte'
  import Result from './Result.svelte'
  import { formsOf } from './state.svelte'
  import Tool from './Tool.svelte'

  const { api, view } = useEmevd()
  const filter = $derived(formsOf(api.id, view.view).problems)
  const answer = resource(() => api.call('emevd/problems', { view: view.view }), {
    outdated: scriptOutdated(api.id, () => view.view),
  })
  const shown = $derived(answer.value)
  const kinds = $derived((shown?.kinds ?? []).map(([kind, count]) => `${t(`EMEVD_Problem_${kind}`)} ${count}`))
</script>

{#snippet problem({ cells: [where, kind = '', detail, warning] }: ListRow)}
  <span class="kit-cut" {@attach tooltip({ text: warning || t(`${kind}_TT`), wide: true })}>
    {where} <span class="kind">{t(kind)}</span> <span class="detail">{detail}</span>
  </span>
{/snippet}

<Tool hint={t('EMEVD_ProblemsTool_Hint')}>
  {#if answer.error}<ErrorPanel error={answer.error} compact />{/if}
  {#if shown === null}
    <p>{t('EMEVD_ProblemsTool_No_File')}</p>
  {:else if shown}
    <Section title={t('EMEVD_ProblemsTool_Summary_Header')} tip={t('EMEVD_ProblemsTool_Summary_Header_TT')}>
      {#if shown.count}
        <p role="status">{t('EMEVD_ProblemsTool_Count', shown.count, shown.file, kinds.join(', '))}</p>
      {:else}
        <p role="status" class="none">{t('EMEVD_ProblemsTool_None', shown.file)}</p>
      {/if}
    </Section>
    {#if shown.count}
      {const title = $derived(t('EMEVD_ProblemsTool_List_Header'))}
      <Section {title} tip={t('EMEVD_ProblemsTool_List_Header_TT')} fill>
        <SearchField
          value={filter.text}
          exact={filter.exact}
          onfilter={(text, exact) => void Object.assign(filter, { text, exact })}
          label={title}
        />
        <Result
          source="emevd/problems"
          label={title}
          args={{ filter: filter.text, exact: filter.exact }}
          row={problem}
        />
      </Section>
    {/if}
  {/if}
</Tool>

<style>
  .none {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .kind {
    color: var(--ImGui_Warning_Text_Color);
  }

  .detail {
    color: var(--kit-muted);
  }
</style>
