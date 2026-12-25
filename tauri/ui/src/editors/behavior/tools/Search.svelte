<!-- Finds events, variables, animations, states and named objects (`HavokBehaviorSearchTool.cs`). -->
<script lang="ts">
  import { Button, Checkbox, finishEdits, Section, Select, t, TextField } from '$lib/kit'
  import type { SearchMode } from '../../../bindings/ed-havok/behavior_tools'
  import { useBehavior } from '../ui/shared.svelte'
  import Scan from './Scan.svelte'
  import { formsOf } from './state.svelte'

  const behavior = useBehavior()
  const { api, of } = behavior
  const form = formsOf(api.id, of.view).search

  const modes = ['Event', 'Variable', 'Animation', 'State', 'Name'] as const satisfies readonly SearchMode[]

  function start() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const { mode, text, exact, scope } = form
    if (!text.trim()) return
    const args = { ...of, scope, search: { mode, text, exact } }
    void form.job.run((options) => api.startTask('behavior/search', args, options))
  }
</script>

<Scan
  {behavior}
  {form}
  texts="HAVOK_SearchTool"
  tip={(text) => `${text}\n\n${t('HAVOK_Scan_Result_TT')}`}
  notRun={t('HAVOK_SearchTool_Not_Run')}
>
  <Section title={t('HAVOK_SearchTool_Search_Header')} tip={t('HAVOK_SearchTool_Search_Header_TT')}>
    <Select
      value={form.mode}
      options={modes.map((mode) => ({
        value: mode,
        label: t(`HAVOK_SearchView_Mode_${mode}`),
        tip: t(`HAVOK_SearchView_Mode_${mode}_TT`),
      }))}
      label={t('HAVOK_SearchTool_Search_Header')}
      tip={t('HAVOK_SearchView_Mode_TT')}
      onselect={(mode) => void (form.mode = mode as SearchMode)}
    />
    <TextField
      value={form.text}
      oncommit={(text) => void (form.text = text)}
      label={t(`HAVOK_SearchView_Hint_${form.mode}`)}
      placeholder={t(`HAVOK_SearchView_Hint_${form.mode}`)}
    />
    <Checkbox checked={form.exact} onchange={(on) => void (form.exact = on)} tip={t('HAVOK_SearchView_Exact_TT')}>
      {t('HAVOK_SearchView_Exact')}
    </Checkbox>
  </Section>
  {#snippet buttons(blocked)}
    <Button primary onclick={start} disabled={blocked} tip={t('HAVOK_SearchView_Search_TT')}>
      {t('HAVOK_SearchView_Search')}
    </Button>
  {/snippet}
  {#snippet summary({ count })}<p>{t('HAVOK_SearchView_Count', count)}</p>{/snippet}
</Scan>
